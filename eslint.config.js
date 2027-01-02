// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

import js from "@eslint/js";

export default [
  { ignores: ["target/", "node_modules/", ".claude/"] },
  js.configs.recommended,
  {
    files: ["extension/**/*.js", "tests/**/*.js"],
    languageOptions: {
      ecmaVersion: 2024,
      sourceType: "module",
      globals: {
        global: "readonly",
        console: "readonly",
        TextDecoder: "readonly",
        TextEncoder: "readonly",
      },
    },
  },
];
