# Third-party code, pictures and data

| What | Where in Max EFI | From | Licence |
|---|---|---|---|
| Window layout (sidebar, toolbar, pages), PC / laptop / USB stick pictures | `src/style.css`, `public/art/pc*.webp`, `public/art/laptop*.webp`, `public/art/stick-*.webp` | [Hackbook](https://github.com/aalmamunsikder/hackbook) | BSD 3-Clause, text below |
| OpenCore, its drivers and tools (downloaded at build time) | user's EFI folder | [acidanthera/OpenCorePkg](https://github.com/acidanthera/OpenCorePkg) | BSD 3-Clause |
| Kexts (downloaded at build time) | user's EFI folder | acidanthera, OpenIntelWireless and others | each project's own licence |
| macOS Recovery protocol and the Apple chunklist public key | `core/src/recovery.rs` | [macrecovery.py](https://github.com/acidanthera/OpenCorePkg/tree/master/Utilities/macrecovery) | BSD 3-Clause |
| Settings knowledge | `rules/` | [Dortania guides](https://dortania.github.io/) | CC BY-NC-SA 4.0 (facts, rewritten) |
| Font Inter | bundled through `@fontsource/inter` | [rsms/inter](https://github.com/rsms/inter) | SIL Open Font License 1.1 |

The macOS version pictures in `public/art/*.jpg` are Max EFI's own drawings. Apple's wallpapers are not part of Max EFI; a user may put his own pictures into `%APPDATA%\MaxEFI\Backgrounds`.

## Hackbook licence

BSD 3-Clause License

Copyright (c) 2026, the Hackbook authors

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
