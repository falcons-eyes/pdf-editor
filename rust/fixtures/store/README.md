A made-up data store in the format the Electron app writes (`JSON.stringify`, no trailing newline).
Invented names and data only. Used by `crates/sw-store/tests/store.rs`, which copies it to a temp dir;
never open it in place. Unknown keys (`tags`, `future`, `lockedByNewVersion`, `hint`, `algo`, `threshold`,
`folder`, `size`, `zoomPref`, `note`, `color`) stand in for fields a newer app version might add.
