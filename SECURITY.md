# Security

## Report a problem

Please do not open a public issue: everyone could then use the problem before it is corrected. Use one of these instead:

- on GitHub, [report it privately](https://github.com/perrein/meterwink/security/advisories/new);
- or write to contact@meterwink.com.

What helps most: the version of MeterWink and the board, both in the settings, under “Device”, what someone could do with the problem,
and the steps to see it happen. Leave out your own passwords, and check the log or the photos before you send them.

If the problem is confirmed, it is corrected in a new version, and the page of that version tells it. You are named there
if you wish.

## Versions that get corrections

Only the [last version](https://github.com/perrein/meterwink/releases/latest). A device looks for it by itself, and offers
it in its settings, under "Device", "Update".

## What the device protects, and what it does not

- It is made for a home network. Do not open it to the Internet: its pages use HTTP, without encryption.
- Without a password for the pages, everyone on your network can open them. Set one in the settings, under “Network”.
- Away from your networks, a device without a password locks its settings.
- It only installs by itself a firmware signed by the project. A file that you choose by hand is not checked.
- Whoever holds the device can open it again with its button or its USB cable, and read what it stores, Wi-Fi passwords
  included. Erase it before you give it away, and keep its memory card.

The README has the details of each rule.
