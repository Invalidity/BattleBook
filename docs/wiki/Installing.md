# Installing

Each release on the [Releases page](https://github.com/Invalidity/BattleBook/releases)
has three files:

| File | For |
| --- | --- |
| `BattleBook-<version>-windows-x86_64.zip` | Windows 10 and 11, 64-bit |
| `BattleBook-<version>-linux-x86_64.tar.gz` | 64-bit Linux with Vulkan drivers |
| `SHA256SUMS.txt` | The checksum of each archive |

GitHub Actions builds every release from the tagged commit, and the build log
is public with the repository. If you'd rather not trust a prebuilt binary,
[build from source](Building-from-source.md).

## Windows

1. Download the zip and unzip it anywhere, for example
   `C:\Users\<you>\Apps\BattleBook`.
2. Run `battlebook.exe`.
3. The exe isn't code-signed, so the first run shows a SmartScreen warning
   ("Windows protected your PC"). Choose **More info**, then **Run anyway**.

It opens as an ordinary window. Drag it by its top strip and close it with
**Close**.

Record session and the overlay also need [Npcap](https://npcap.com/), which is
free for personal use. Without it the rest of the app works, and the Record
session page says what's missing. Restart BattleBook after installing it. Read
[Fair play](Fair-play.md) before you use them.

## Linux

```sh
tar -xzf BattleBook-<version>-linux-x86_64.tar.gz
./BattleBook-<version>-linux-x86_64/battlebook
```

It needs a working Vulkan driver (Mesa's is fine) and X11 or Wayland. The
build targets Ubuntu 22.04's libraries, so newer distributions work too.

Record session and the overlay also need libpcap, and your user needs
permission to capture network traffic. The overlay is made for Windows: on
Linux it can't follow the game window, so its widgets stay on the primary
display.

## Checking a download

Compare the file's SHA-256 with its line in `SHA256SUMS.txt`.

Windows PowerShell:

```powershell
Get-FileHash .\BattleBook-<version>-windows-x86_64.zip -Algorithm SHA256
```

Linux, in the folder with both files:

```sh
sha256sum --check --ignore-missing SHA256SUMS.txt
```

A checksum shows that the file wasn't damaged or swapped after the release
was published. It doesn't show who built it; for that, build from source.
