# Native hour format

Read the preference on the app thread when opening or resuming a screen. Keep the existing display default if the query is unavailable.

```rust
use cmf_wp2_app::{Api, HourFormat};

fn use_twelve_hours(api: &Api) -> bool {
    api.hour_format().unwrap_or(HourFormat::TwentyFour) == HourFormat::Twelve
}
```

The result affects display only. Timestamps, time zones and elapsed durations are unchanged. The WP2 loader status bar still uses its own formatting.

## Compatibility

A standalone lv_submit record [0x27, 0, 0, 0] returns 12 or 24. The loader validates the app buffer before reading the property. No payload, new table entry, ABI bump, phone RPC or firmware stub change is required. Older loaders can reject the record. The SDK returns None for every other result and skips the call below ABI 1.2. Existing apps do not issue this query.

## Firmware evidence

| Model | ux2sys dispatcher | Property | Callback | Settings byte | Setter store |
| --- | --- | --- | --- | --- | --- |
| WP2 1.0.0.73 | 0x100E082C | 0x7C | 0x100E110C | 0x3800781B | 0x100D47AC |
| WP3 1.0.1.77 | 0x100DA21C | 0x82 | 0x100DABBC | 0x3800A393 | 0x100C71F4 |

Addresses are instruction addresses without the Thumb bit. Both callbacks widen a byte at settings offset 0x23 into a word. The dispatcher returns a non-null pointer on success. WP3 property 0x7C instead returns the constant 5. Recheck dispatch tables on future firmware versions.

Nothing X for Android uses AppConfigProvider.init24Hour (cached preference or NtSystemRuntime.is24Hour, backed by Android DateFormat.is24HourFormat). UserProvider.syncWatch24Hour converts the boolean into a single byte for send24HourSwitch (message 0xF5, command 0x005F). A true 24-hour preference maps to 0, false to 1. Both firmware time_system_type setters copy the one-byte payload at offset 11 into the setting. This is a static trace of the Android client and firmware, not a captured phone exchange.

## Emulator verification

With each model booted in an isolated QEMU instance, load the corresponding relocated release loader in scratch RAM, set a disposable app block and call lv::submit with the standalone record. Change the emulated settings byte through 0, 1, 2, 0. Expected and observed results on both models were 24, 12, -95, 24. This exercises the compiled request handler and native getter. It does not exercise BLE delivery, persistence or a full app launch.
