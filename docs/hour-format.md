# Native hour format

Read the preference on the app thread when opening or resuming a screen. Keep the existing display default if the query is unavailable.

```rust
use cmf_wp2_app::{Api, HourFormat, time_of_day};

fn draw(api: &Api) {
    let format = api.hour_format().unwrap_or(HourFormat::TwentyFour);
    let start = time_of_day::of_day(format, 13 * 60 + 30); // "13:30" or "1:30 PM"
    show(start.as_str());
}
```

`cmf_wp2_app::time_of_day` writes the text, without allocation and on any loader (it's plain code in the app):

| Call | 24 hours | 12 hours |
| --- | --- | --- |
| `time(format, 9, 5)` | `09:05` | `9:05 AM` |
| `of_day(format, minutes)`, minutes from midnight of any day | `09:05` | `9:05 AM` |
| `hour(format, 9)`, for a narrow label | `09:00` | `9 AM` |
| `twelve(13)`, the parts for a format of your own | | `(1, true)`, true = PM |

The result is at most 8 bytes of ASCII. Don't add an app setting for the format.

The result affects display only. Keep using raw hours (0–23) for calculations and protocol messages.
The WP2 status bar follows the same preference on its existing half-second refresh. It shows 6:05 or
18:05 and keeps 12-hour formatting if the preference is unavailable. WP3 has no loader status bar.
Ember's quick settings (`fw/wp2-stub/src/shade.rs`, both watches) read it each time they are pulled down.

The [face-clock](../sdk/examples/face-clock/src/main.rs) and [API demo](../sdk/examples/api-demo/src/main.rs)
examples check on redraw. They include AM/PM in 12-hour mode and keep their original 24-hour display on
older loaders. The API demo's `!time` reply always uses raw time. A phone setting change is visible only
after it reaches the watch. There is no change event or phone request in this API.

## Compatibility

The [standalone query](abi-1.4.md#hour-format) uses the existing `lv_submit` entry from ABI 1.2.
The SDK skips the query on older ABIs and returns `None` when a loader rejects it. Existing apps
do not issue this query. The loader update requires no firmware or stub change.

## Firmware evidence

| Model | ux2sys dispatcher | Property | Callback | Settings byte | Setter store |
| --- | --- | --- | --- | --- | --- |
| WP2 1.0.0.73 | 0x100E082C | 0x7C | 0x100E110C | 0x3800781B | 0x100D47AC |
| WP3 1.0.1.77 | 0x100DA21C | 0x82 | 0x100DABBC | 0x3800A393 | 0x100C71F4 |

Addresses are instruction addresses without the Thumb bit. Both callbacks widen a byte at settings offset 0x23 into a word. The dispatcher returns a non-null pointer on success. WP3 property 0x7C instead returns the constant 5. Recheck dispatch tables on future firmware versions.

Nothing X for Android uses AppConfigProvider.init24Hour (cached preference or NtSystemRuntime.is24Hour, backed by Android DateFormat.is24HourFormat). UserProvider.syncWatch24Hour converts the boolean into a single byte for send24HourSwitch (message 0xF5, command 0x005F). A true 24-hour preference maps to 0, false to 1. Both firmware time_system_type setters copy the one-byte payload at offset 11 into the setting. This is a static trace of the Android client and firmware, not a captured phone exchange.

## Emulator verification

With each model booted in an isolated QEMU instance, load the corresponding relocated release loader in scratch RAM, set a disposable app block and call lv::submit with the standalone record. Change the emulated settings byte through 0, 1, 2, 0. Expected and observed results on both models were 24, 12, -95, 24. This exercises the compiled request handler and native getter. This check alone does not exercise BLE delivery, persistence or a full app launch.

For a WP2 UI check, install the API demo and face-clock in a disposable emulator. With the demo visible,
change the emulated settings byte from 0 to 1 and back within a minute. The status bar and the demo
should both change on their next refresh. A value of 2 should restore the respective fallbacks.
Run both examples on a loader predating the query to check the same fallback behaviour.
