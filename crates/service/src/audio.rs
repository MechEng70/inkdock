// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Talks to PipeWire through its PulseAudio interface, on a thread of its own.

use std::{
    cell::{Cell, RefCell},
    io::{Read, Write},
    os::{fd::AsRawFd, unix::net::UnixStream},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use libpulse_binding::{
    callbacks::ListResult,
    context::{Context, FlagSet, State, subscribe::InterestMaskSet},
    mainloop::{
        api::Mainloop as _,
        events::io::FlagSet as IoFlags,
        standard::{IterateResult, Mainloop},
    },
};

use crate::mic::{Input, Mute};

/// Every input as it is now, or `None` when the sound server is gone.
pub type Snapshot = Option<Vec<Input>>;

pub struct Audio {
    commands: mpsc::Sender<Mute>,
    wake: UnixStream,
}

impl Audio {
    /// Starts watching. Snapshots arrive after every change.
    pub fn start() -> std::io::Result<(Self, UnboundedReceiver<Snapshot>)> {
        let (wake, woken) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        woken.set_nonblocking(true)?;
        let (commands, inbox) = mpsc::channel();
        let (out, snapshots) = unbounded();
        std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                while !out.is_closed() {
                    let _ = watch(&inbox, &woken, &out);
                    let _ = out.unbounded_send(None);
                    // The sound server may be restarting.
                    std::thread::sleep(Duration::from_secs(1));
                }
            })?;
        Ok((Self { commands, wake }, snapshots))
    }

    pub fn apply(&self, mutes: Vec<Mute>) {
        for m in mutes {
            let _ = self.commands.send(m);
        }
        // A full pipe already means there is something to read.
        let _ = (&self.wake).write(&[1]);
    }
}

/// Runs until the connection is lost.
fn watch(
    inbox: &mpsc::Receiver<Mute>,
    woken: &UnixStream,
    out: &UnboundedSender<Snapshot>,
) -> Option<()> {
    let mut mainloop = Mainloop::new()?;
    let mut context = Context::new(&mainloop, "InkDock")?;
    context.connect(None, FlagSet::NOAUTOSPAWN, None).ok()?;
    let mut turn = |context: &Context| match (mainloop.iterate(true), context.get_state()) {
        (IterateResult::Success(_), State::Failed | State::Terminated) => None,
        (IterateResult::Success(_), state) => Some(state),
        _ => None,
    };
    while turn(&context)? != State::Ready {}

    // Wakes the loop when a command is waiting.
    let _wake = {
        let mut woken = woken.try_clone().ok()?;
        mainloop.new_io_event(
            woken.as_raw_fd(),
            IoFlags::INPUT,
            Box::new(move |_, _, _| {
                let mut buffer = [0; 64];
                while matches!(woken.read(&mut buffer), Ok(1..)) {}
            }),
        )?
    };

    let changed = Rc::new(Cell::new(true));
    let reading = Rc::new(Cell::new(false));
    context.set_subscribe_callback(Some(Box::new({
        let changed = changed.clone();
        move |_, _, _| changed.set(true)
    })));
    // The server itself changes when another input is in use.
    context.subscribe(InterestMaskSet::SOURCE | InterestMaskSet::SERVER, |_| {});
    let used = Rc::new(RefCell::new(None));

    loop {
        for m in inbox.try_iter() {
            context
                .introspect()
                .set_source_mute_by_index(m.index, m.muted, None);
            changed.set(true);
        }
        if changed.get() && !reading.get() {
            changed.set(false);
            reading.set(true);
            // Answered before the list.
            context.introspect().get_server_info({
                let used = used.clone();
                move |server| {
                    let name = server.default_source_name.as_deref().map(str::to_owned);
                    used.replace(name);
                }
            });
            let list = RefCell::new(Vec::new());
            let (reading, out, used) = (reading.clone(), out.clone(), used.clone());
            context
                .introspect()
                .get_source_info_list(move |item| match item {
                    ListResult::Item(s) => {
                        if s.monitor_of_sink.is_none() {
                            list.borrow_mut().push(Input {
                                index: s.index,
                                name: s.name.as_deref().unwrap_or_default().to_owned(),
                                muted: s.mute,
                                is_used: s.name.is_some()
                                    && s.name.as_deref() == used.borrow().as_deref(),
                            });
                        }
                    }
                    ListResult::End => {
                        reading.set(false);
                        let _ = out.unbounded_send(Some(list.take()));
                    }
                    ListResult::Error => reading.set(false),
                });
        }
        match (mainloop.iterate(true), context.get_state()) {
            (IterateResult::Success(_), State::Ready) => {}
            _ => return None,
        }
    }
}
