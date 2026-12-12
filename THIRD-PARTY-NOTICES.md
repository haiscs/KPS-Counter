# Third-party notices

`KPS-Counter.exe` includes code from the following Rust crates, linked statically. KPS Counter
uses each one under the MIT license where several licenses are offered, except `ogg`, which is
only offered under the BSD 3-Clause license (its full text is below).

| Crate | Version | License used | Copyright |
|---|---|---|---|
| [serde_json](https://crates.io/crates/serde_json) | 1.0 | MIT | The serde_json authors |
| [serde_core](https://crates.io/crates/serde_core) | 1.0 | MIT | The Serde authors |
| [itoa](https://crates.io/crates/itoa) | 1.0 | MIT | The itoa authors |
| [zmij](https://crates.io/crates/zmij) | 1.0 | MIT | The zmij authors |
| [memchr](https://crates.io/crates/memchr) | 2.8 | MIT | Copyright (c) 2015 Andrew Gallant |
| [lewton](https://crates.io/crates/lewton) | 0.10 | MIT | Copyright (c) 2016 est31 and contributors |
| [ogg](https://crates.io/crates/ogg) | 0.8 | BSD-3-Clause | Copyright (c) 2016-2017 est31 and contributors; Copyright (c) 2002-2015 Xiph.org Foundation |
| [byteorder](https://crates.io/crates/byteorder) | 1.5 | MIT | Copyright (c) 2015 Andrew Gallant |
| [tinyvec](https://crates.io/crates/tinyvec) | 1.13 | MIT | Copyright (c) 2019 Daniel "Lokathor" Gee |
| [windows-sys](https://crates.io/crates/windows-sys), windows-targets, windows_x86_64_msvc | 0.59 / 0.52 | MIT | Copyright (c) Microsoft Corporation |

The Rust standard library is included under the MIT license (Copyright (c) The Rust Project
Developers).

## MIT License

Applies to every crate above except `ogg`, with the copyright line given in the table.

```
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## ogg — BSD 3-Clause License

```
Copyright (c) 2016-2017 est31 <MTest31@outlook.com> and contributors
Copyright (c) 2002-2015 Xiph.org Foundation

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

- Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

- Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

- Neither the name of the Xiph.org Foundation nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
``AS IS'' AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL THE FOUNDATION
OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
