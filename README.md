# Stash Bag Capacity (PengVIn)

Standalone pure-Rust PengVIn ABI v1.6 mod that lets you customize stash bag loot capacity live from PengVIn's mod settings — no hotkeys, no extra menu, and no C++ compiler required.

## Features

- **Live PengVIn Mod Settings** (no restart needed):
  - **Enable Stash Bag Capacity:** toggle on/off at any time.
  - **Capacity Mode:**
    - **Vanilla (Original)** — untouched volume buckets.
    - **Light (Halve Bucket)** — halves each loot item's volume category (`bucket / 2`).
    - **Medium (Third Bucket)** — reduces volume categories to a third (`bucket / 3`).
    - **Large (Fifth Bucket)** — reduces volume categories to a fifth (`bucket / 5`).
    - **Max (Category 0)** — treats all stash-bag loot as volume category `0` (smallest bucket, maximum capacity).
    - **Custom** — uses the **Custom Max Volume Bucket** (`0–18`) and **Custom Bucket Reduction** (`0–18`) sliders.
- **Clean ABI v1.6 Detour Chain:** hooks only `ITEMDATABASE::_ITEMDATABASE_DOES_ITEM_HAVE_ANY_TAG` (`0x03E8CA20`) via `host->detours`, so it chains cleanly alongside VISE, ExtendedShops, and other mods.
- Loot values and drop rates are untouched.
- Targets the title build `1.0.2.1` (PE timestamp `1794606036`); disables itself safely on any other build.

## Install via PengVIn

In PengVIn, go to **Mods → Browse → Sources** and add this repository URL. PengVIn will build and install `libstash_bag_capacity.so` automatically.

## License

MIT. See [LICENSE](LICENSE).
