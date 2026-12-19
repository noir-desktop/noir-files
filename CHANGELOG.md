# Changelog

## [0.7.0](https://github.com/noir-desktop/noir-files/compare/v0.6.0...v0.7.0) (2026-12-19)


### Features

* **ops:** add clipboard, undo stack and drop decision modules ([8bedd6b](https://github.com/noir-desktop/noir-files/commit/8bedd6b80864f1621c2e1349d9ef752c79e02aff))
* **ops:** add paste, undo and drag and drop to the file views ([288a3be](https://github.com/noir-desktop/noir-files/commit/288a3beb8495e20374118846a4a734793cdb22ff))

## [0.6.0](https://github.com/noir-desktop/noir-files/compare/v0.5.0...v0.6.0) (2026-12-19)


### Features

* **browse:** copy, move and open every selected item with counts ([278027b](https://github.com/noir-desktop/noir-files/commit/278027b4675a4888ddac9aa93e542fabdabb8589))
* **browse:** invert the selection from the views and the path bar menu ([6f5bb1b](https://github.com/noir-desktop/noir-files/commit/6f5bb1bcd90b50bec75d350da664d52e3e4f32e0))
* **browse:** keep multi-selection on right-click with a scoped menu ([bfa24b1](https://github.com/noir-desktop/noir-files/commit/bfa24b1c10adabd0f2da3b1c347870255f7bae02))
* **browse:** select all and select none from the file views ([ec49156](https://github.com/noir-desktop/noir-files/commit/ec491565d9fef5fa681a161da6646879c03792ef))
* **browse:** select several items with MultiSelection and a counting pill ([e5a9527](https://github.com/noir-desktop/noir-files/commit/e5a9527b314cdac9badbc1082227223ab5a6b47a))
* **browse:** trash every selected item with counted toasts ([37cee35](https://github.com/noir-desktop/noir-files/commit/37cee35525bc71c8c36265e3f497b5740e373edf))


### Bug Fixes

* **browse:** require single selection for rename and bookmark actions ([8c1ad41](https://github.com/noir-desktop/noir-files/commit/8c1ad4153bba94211645a934ccff982e307c209c))

## [0.5.0](https://github.com/noir-desktop/noir-files/compare/v0.4.0...v0.5.0) (2026-12-19)


### Features

* **places:** show external drives in the sidebar with eject ([78735f9](https://github.com/noir-desktop/noir-files/commit/78735f9b7ff1ac373710ba13d0b79eabad6421bf))

## [0.4.0](https://github.com/noir-desktop/noir-files/compare/v0.3.0...v0.4.0) (2026-12-19)


### Features

* **ui:** add Ctrl+B as a sidebar toggle shortcut ([eaa2b67](https://github.com/noir-desktop/noir-files/commit/eaa2b6779731286e2cf4ade9e71acf3ea3d68e78))
* **ui:** replace the New folder header button with a search button ([9946d18](https://github.com/noir-desktop/noir-files/commit/9946d180e835cf899e6c35a9a762b643b64f6689))
* **ui:** show the filter in place of the path bar on Ctrl+F ([694413f](https://github.com/noir-desktop/noir-files/commit/694413f71d421e46c684a74829cc6b1eb41c3855))
* **ui:** turn the search button into a close button while filtering ([af332a1](https://github.com/noir-desktop/noir-files/commit/af332a11cb0be1460692a7c86d9fdf0c74523af0))


### Bug Fixes

* **ui:** clone the title stack for the search button click handler ([bc8480b](https://github.com/noir-desktop/noir-files/commit/bc8480b8b9c73196b3580d95005492449a4ca6c3))
* **ui:** keep focus on the filter when the close button is clicked ([499e9c1](https://github.com/noir-desktop/noir-files/commit/499e9c1f0d4291b35a6ac3f243f0b5190a4f5a70))

## [0.3.0](https://github.com/noir-desktop/noir-files/compare/v0.2.0...v0.3.0) (2026-12-19)


### Features

* **packaging:** install the desktop entry and icon with a user install script ([0693609](https://github.com/noir-desktop/noir-files/commit/06936098052cb6cda545ad719df4aee6920a3ffb))
* **ui:** toggle and resize the left sidebar ([848a644](https://github.com/noir-desktop/noir-files/commit/848a644ec59717428b442b5f3ad2e1aab91dc71f))


### Bug Fixes

* **ui:** keep the font weight unchanged when an item is selected ([d6a1ffb](https://github.com/noir-desktop/noir-files/commit/d6a1ffb7d9cf49bebe55454b3013b7c6326f46a8))

## [0.2.0](https://github.com/noir-desktop/noir-files/compare/v0.1.0...v0.2.0) (2026-12-19)


### Features

* **ui:** sort by header click and resizable columns with a name minimum ([013e4a2](https://github.com/noir-desktop/noir-files/commit/013e4a26598054536431eca6a4f904807b87f064))

## 0.1.0 (2026-12-19)


### Features

* file operations via context menu and dialogs ([c7db222](https://github.com/noir-desktop/noir-files/commit/c7db2222e37d818b718ec7d7cc2169ef75182199))
* gtk bookmarks in the sidebar ([9a674be](https://github.com/noir-desktop/noir-files/commit/9a674bea965c6406593e6db7753833368dbca16e))
* icon grid view with persisted view switch ([d20320b](https://github.com/noir-desktop/noir-files/commit/d20320bab11f936963835b50005c26791d30c51e))
* list real Home files in themed ColumnView ([1bdaa47](https://github.com/noir-desktop/noir-files/commit/1bdaa47a4dde1252620d0461d20dba1193bc8988))
* live filter and floating selection pill ([ce0bcf7](https://github.com/noir-desktop/noir-files/commit/ce0bcf7e81faf806ec956373993251caee064b18))
* live reload on external changes plus finished README ([fd00d29](https://github.com/noir-desktop/noir-files/commit/fd00d29f3e69d4c42518d51079170665c0ff2e76))
* navigate by places, path segments and history ([79c0730](https://github.com/noir-desktop/noir-files/commit/79c0730fc1443b32e860481b2488ad8a070cb176))
* network connect, browse and disconnect ([b10bc86](https://github.com/noir-desktop/noir-files/commit/b10bc86826b8576c59574393ec3bf563f34b5fbf))
* Paper Lucide file icons in both views ([c9f89b2](https://github.com/noir-desktop/noir-files/commit/c9f89b2beab3f53d563844db7e4403b9c723d2fc))
* **ui:** refine Paper layout, native places, menus, and window sizing ([c68c376](https://github.com/noir-desktop/noir-files/commit/c68c376b9e667cdb22cf85bbf9db985cc07f1bfe))


### Bug Fixes

* lock sidebar to a fixed 232px with OverlaySplitView ([8e1f45d](https://github.com/noir-desktop/noir-files/commit/8e1f45dd48f32415844a7e164f309a556959b2c4))
* **release:** reset version to 0.0.0 and omit component prefix in tag ([2cd1ad1](https://github.com/noir-desktop/noir-files/commit/2cd1ad1262e27f9a1d48c8533ea5617687357e27))
* **server:** normalize ssh:// to sftp:// and detect cancelled mounts ([9e12a29](https://github.com/noir-desktop/noir-files/commit/9e12a2978f393c8045b474438f9f7fe943f7a294))
* single continuous border for selected list rows ([6f1e1a7](https://github.com/noir-desktop/noir-files/commit/6f1e1a7102c7718ecba77ea3f17852176135195d))
* single grid selection border and tighter spacing ([476c0b7](https://github.com/noir-desktop/noir-files/commit/476c0b787801907b765503c567eec72bbdb424f2))
* themed folder icons and single bookmark menu per click ([40a9095](https://github.com/noir-desktop/noir-files/commit/40a90958966318cae00273a1591ed782ffed7a7d))
* **ui:** copy directories recursively, scope BackSpace, and silence cancelled mounts ([b14c3dd](https://github.com/noir-desktop/noir-files/commit/b14c3dd63c568f9fab99cc30862335f91dca63d9))
