// SPDX-FileCopyrightText: 2026-2027 l5yth
// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The `lagerbuch` binary. Everything it does lives in [`lagerbuch::cli`].

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    // Arguments that are not valid Unicode are passed on with replacement
    // characters. A path damaged that way fails to open and is reported.
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned());
    let code = lagerbuch::cli::run(args, &mut io::stdout().lock(), &mut io::stderr().lock());
    ExitCode::from(code)
}
