// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

fn main() -> std::process::ExitCode {
    videolore_setup::run(
        std::env::args_os().skip(1).collect(),
        &videolore_setup::Real,
    )
}
