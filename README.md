# ThisIsRAW

**Built on RapidRAW. Built by ColrBent.**

ThisIsRAW is an independent photo-editing application based on the RapidRAW
1.6 codebase. It preserves RapidRAW's fast, non-destructive, GPU-accelerated
foundation while adding integrated library, culling, organization, masking,
export, and workflow enhancements.

RapidRAW was created by Timon Käch (CyberTimon). ThisIsRAW is built and
maintained separately by ColrBent and is not an official RapidRAW release.

## Project Direction

ThisIsRAW extends RapidRAW without needlessly diverging from its proven
architecture. Development aims to:

- Preserve established editing behavior wherever practical.
- Follow the existing code organization, UI patterns, and engineering
  conventions.
- Reuse and extend shared components and abstractions.
- Keep changes focused, maintainable, and compatible with future upstream
  improvements where possible.
- Improve professional editing, culling, organization, and productivity
  workflows.

See [FEATURES.md](docs/FEATURES.md) for the concise feature inventory maintained for
this version.

## Versioning

ThisIsRAW uses independent semantic versioning beginning at `1.0.0`.
Patch releases contain fixes and small refinements (`1.0.1`), minor releases
add backward-compatible features (`1.1.0`), and major releases contain breaking
or compatibility-changing updates (`2.0.0`).

Production builds created from `main` use the plain semantic version. Builds
from any other branch automatically append a sanitized branch prerelease
suffix, such as `1.0.3-develop` or `1.0.3-feature-masks`.

## Installing on macOS

ThisIsRAW needs macOS 14 (Sonoma) or later.

The macOS release is not signed with an Apple Developer ID or notarized by
Apple, so macOS blocks it the first time it is opened with a message that it
"cannot verify" ThisIsRAW or that the app "is damaged". To open it anyway:

1. Drag ThisIsRAW from the DMG into Applications and try to open it once.
2. Open **System Settings → Privacy & Security**, scroll down, and click
   **Open Anyway** next to the ThisIsRAW message. Confirm with your password.

Alternatively, remove the download quarantine in Terminal:

```bash
xattr -dr com.apple.quarantine /Applications/ThisIsRAW.app
```

This is needed once per installed version. After an update, macOS may also
ask again for access to your photo folders.

## Inherited RapidRAW Foundation

Because ThisIsRAW is built on RapidRAW 1.6, it retains core capabilities such
as:

- Non-destructive RAW image editing.
- GPU-accelerated image processing.
- Library browsing, filtering, tagging, ratings, and color labels.
- Batch workflows, presets, masking, metadata, and export tools.
- The upstream architecture for Linux, macOS, Windows, and Android.

For upstream information, visit the
[RapidRAW repository](https://github.com/CyberTimon/RapidRAW).

## Building from Source

Install the platform prerequisites for Tauri, Node.js, npm, and Rust. Then run:

```bash
npm install
npm start
```

To create a production build:

```bash
npm run tauri -- build
```

Useful validation commands:

```bash
npm run build
npm run typecheck
npm run lint
npm run i18n:runtime-check
```

The inherited full TypeScript check currently contains known diagnostics.
Changes should still avoid introducing errors in modified files.

## Contributing

Contributions should integrate naturally with the existing codebase. Before
adding a new type, component, hook, utility, command, style, or state field,
check whether an existing abstraction can be reused or extended.

Issues affecting general RAW-format support may originate in
[rawler](https://github.com/dnglab/dnglab/tree/main/rawler), the RAW processing
library inherited from RapidRAW.

## License and Upstream Attribution

ThisIsRAW is distributed under the same **GNU Affero General Public License,
version 3 (AGPL-3.0)** as RapidRAW.

The original RapidRAW code remains subject to its existing copyright and
attribution notices. ColrBent's modifications are also distributed under
AGPL-3.0. This project does not remove or supersede the rights, notices, or
obligations attached to the upstream work. Refer to [LICENSE](LICENSE) for the
complete license terms.

RapidRAW and its original contributors are acknowledged for the project,
architecture, and functionality on which ThisIsRAW is built.
