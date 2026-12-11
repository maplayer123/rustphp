# RustPHP Encyclopedia Demo

A bilingual English/Russian encyclopedia example served by RustPHP's local PHP-compatible development server.

## Imported content

- **601 English Wikipedia articles**
- **97 Russian Wikipedia articles**
- **698 full-text articles in total**
- Original imported wikitext is preserved alongside the rendered PHP article pages.
- Article pages retain links to the exact source revision and contributor history.
- This is a thematic selection, not a complete Wikipedia dump. No image/media files are imported.

## Restore the example after cloning

The imported article collection is stored in split compressed bundle parts to keep the repository transfer manageable. From this directory run:

```sh
./restore-bundle.sh
```

The script verifies the reconstructed archive checksum and extracts the full example, including `index.php`, importer scripts, manifests, rendered article pages and original wikitext.

Then, from the RustPHP repository root:

```sh
cargo run --release -- --serve 127.0.0.1:19082 examples/wiki
```

Open:

- English catalogue: <http://127.0.0.1:19082/?page=all-articles&lang=en>
- Russian catalogue: <http://127.0.0.1:19082/?page=all-articles&lang=ru>

## Attribution and license

Wikipedia article text is available under the **Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)** license. This project preserves the source page, exact revision identifier, and contributor-history links on imported article pages. The original wikitext is included in the bundle.

- [CC BY-SA 4.0 license](https://creativecommons.org/licenses/by-sa/4.0/)
- [English Wikipedia](https://en.wikipedia.org/)
- [Russian Wikipedia](https://ru.wikipedia.org/)

RustPHP is an independent hobby project and is not affiliated with the Wikimedia Foundation.
