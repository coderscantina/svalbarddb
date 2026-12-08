# Drive fulfillment runbook

How to flash, verify and ship a 199 EUR 1 TB SvalbardDB drive with a Pro key. Prebuilt drives carry only entries with `redistributable = true` ([0004](../decisions/0004-no-mirror.md)). The customer's Pro key never goes onto the drive.

## What to buy

An external 1 TB USB-C NVMe SSD, for example a Samsung T7 1 TB or a SanDisk Extreme Portable 1 TB.

- USB 3.2 Gen 2 (10 Gbit/s), about 1000 MB/s reads. Models load from the drive, so slower USB 3.0 drives feel slow.
- Metal or rubberized body that survives a backpack. Spinning disks do not.
- Both sell in the EU at a steady price, so a restock is one order.

Format each drive exFAT with the volume name `SVALBARD`. exFAT reads and writes on macOS, Windows and Linux. On macOS, find the disk with `diskutil list external`, then:

```sh
diskutil eraseDisk ExFAT SVALBARD GPT /dev/disk4
```

## One-time setup of the flashing machine

1. Install the `svalbard` release build (`brew install coderscantina/tap/svalbard` or the release download). Check with `svalbard --version`.
2. Activate the fulfillment license, a Pro key Mike keeps for flashing. Do not pass `--kit`, so no entitlement lands on a customer drive.

   ```sh
   svalbard activate <fulfillment key> --label fulfillment
   ```

3. Fetch the signed Pro catalog and its signature into a working folder:

   ```sh
   mkdir -p ~/fulfillment && cd ~/fulfillment
   export AWS_REGION=eu-west-1
   BUCKET=$(aws ssm get-parameter --name /svalbarddb/production/catalog/bucket-name --query Parameter.Value --output text)
   aws s3 cp s3://$BUCKET/pro/catalog-pro.json .
   aws s3 cp s3://$BUCKET/pro/catalog-pro.json.sig .
   ```

   Repeat this step before each batch so drives get the newest catalog.

## Flash one drive

Run in `~/fulfillment` with the drive mounted at `/Volumes/SVALBARD` and the internet on.

1. List the catalog's template profiles. Use the ids it prints for the two tested profiles. The seed catalog's ids are the ones this command lists, the fixture catalog's are `m-series-24` and `rtx-16-32`.

   ```sh
   svalbard host --catalog catalog-pro.json
   ```

2. Plan the drive. `--template` takes the two tested profiles, `--extra-platform` adds the other platforms so runners and `svalbard` builds for all four platforms are on the drive. Put the seed catalog's entry ids for the kit in `<entries>`, a space between each.

   ```sh
   svalbard plan <entries> --catalog catalog-pro.json \
     --template <template 1> --template <template 2> \
     --extra-platform linux-x64 --extra-platform linux-arm64 \
     --target /Volumes/SVALBARD --lang en --lang de \
     --redistributable-only --json > plan.json
   ```

   Expect no output on screen. Exit code 0 means every entry fits and is redistributable. If it fails, do not use `plan.json`:
   - `not redistributable ...` names the entries to drop from `<entries>`.
   - Never put the opt-in uncensored entries in `<entries>`: anything in the `chat-uncensored` slot and `chroma1-hd` ([0011](../decisions/0011-uncensored-slot.md)). `--redistributable-only` refuses them: the slot always, and `chroma1-hd` because the catalog marks it not redistributable.
   - `Not on the kit` lists entries that do not fit or are gone upstream. Drop them or pick a smaller selection.

3. Put the verified catalog on the drive, so `sync` and `update` use it:

   ```sh
   mkdir -p /Volumes/SVALBARD/.svalbard
   cp catalog-pro.json catalog-pro.json.sig /Volumes/SVALBARD/.svalbard/
   ```

4. Download everything. It takes a while and resumes when interrupted: run it again.

   ```sh
   svalbard sync --kit /Volumes/SVALBARD --plan plan.json
   ```

   Expect `N files to download, ...`, a `done` line per file and `Downloaded N files`. It ends with `No svalbard build in bin/ for ...` for the platforms other than this machine's. The next step adds them.

5. Put every platform's `svalbard` build on the drive from the release manifest. It uses the fulfillment entitlement for the Pro catalog.

   ```sh
   svalbard update --kit /Volumes/SVALBARD
   ```

   Expect `svalbard <version>: 3 updated, ...`, a diff with `To download: 0 files` and `The kit is at catalog <revision>.`. Check `ls /Volumes/SVALBARD/bin` shows `macos-arm64`, `windows-x64`, `linux-x64` and `linux-arm64`. A `warning: skipped the svalbard update check` means the release manifest was unreachable: fix the connection and run it again.

6. Check `START.html` and `README.txt` sit at the drive root.

## Verify offline

1. Turn Wi-Fi off and unplug Ethernet.
2. Run:

   ```sh
   svalbard verify --kit /Volumes/SVALBARD
   ```

   It must end with `N files ok (...), 0 missing, 0 corrupt, 0 pending, 0 extra` and exit 0.
3. Eject the drive: `diskutil eject /Volumes/SVALBARD`. Turn the network back on.

## Key card and order

1. Look up the customer's Pro key for the Stripe order (the cloud repo provides the script):

   ```sh
   scripts/license-key.sh production <checkout session id>
   ```

2. Print the key card with:
   - the key, `SVAL-XXXX-XXXX-XXXX`
   - the line `svalbard activate <key> --kit <drive>`
   - a note that `START.html` at the drive root is the offline start page
   - the support contact: <support contact>
3. Never write the key onto the drive.

## Pack and ship

- [ ] `svalbard verify` passed offline and the drive is ejected
- [ ] Key card printed, key matches the Stripe order
- [ ] Drive and key card in the box, drive wrapped against shock
- [ ] Address label matches the Stripe order
- [ ] Tracking number sent to the customer

## When verify fails

1. Connect to the internet, run `svalbard sync --kit /Volumes/SVALBARD`, then run the offline verify again.
2. If it fails a second time, replace the drive: the SSD is faulty. Start over with a new one and keep the bad one out of stock.
