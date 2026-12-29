// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// What the icon in the top bar says, in plain words.

// `state` comes from the service and is null while it does not run. `aside` is
// what the inkdock command found out instead.
export function health({ isTurnedOff, isMissing, state, aside }) {
  const turnedOff = (state ?? aside)?.turnedOff ?? [];
  if (isTurnedOff) {
    return {
      icon: "inkdock-off-symbolic",
      text: ["InkDock is turned off", ...still(turnedOff)].join(". "),
      turnedOff,
    };
  }
  const problems = state ? problemsOf(state) : [];
  if (!state && isMissing)
    problems.push("InkDock's service has stopped. Try Restart InkDock");
  if (problems.length > 0) {
    return {
      icon: "inkdock-problem-symbolic",
      text: problems.join(". "),
      turnedOff,
    };
  }
  const text = state ? "InkDock is running" : "InkDock is starting";
  return {
    icon: "inkdock-symbolic",
    text: [text, ...now(turnedOff)].join(". "),
    turnedOff,
  };
}

// A lower screen that can't be switched is normal on most computers, so it is
// not in here.
function problemsOf({ camera, cameraProblems }) {
  const problems = [];
  if (camera === "blocked")
    problems.push(`Can't turn off: ${cameraProblems.join(", ")}`);
  if (camera === "failed") problems.push("The camera is not working");
  if (camera === "unavailable")
    problems.push("The camera switch is not installed. Run install.sh");
  return problems;
}

const NAMES = { camera: "Camera", microphone: "Microphone" };

function now(turnedOff) {
  return turnedOff.map((what) => `${NAMES[what]} off`);
}

function still(turnedOff) {
  return turnedOff.map((what) => `${NAMES[what]} still off`);
}
