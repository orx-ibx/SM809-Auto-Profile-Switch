# SM809 profile protocol

## USB and Windows HID

Target signature observed from the connected wired model:

| Field | Value |
|---|---|
| VID:PID | `04D9:A09F` |
| USB device release | `0x0301` |
| Manufacturer / product | `E-Signal` / `USB Gaming Mouse` |
| Serial string | Empty |
| USB interface | `2`, Windows path contains `MI_02` |
| HID top-level collection | Usage page `FF00`, usage `FF00`, sole collection on interface 2 |
| Windows report lengths | Feature 9, Output 33, Input 0 |
| Feature report ID | Unnumbered. Pass a leading `00` in the Windows API buffer |
| USB Feature payload | 8 bytes, after removal of the Windows report ID placeholder |

Use SET_FEATURE and GET_FEATURE through HIDAPI or Windows `HidD_SetFeature` and `HidD_GetFeature`. Feature reports correspond to HID class control transfers SET_REPORT (`21/09`) and GET_REPORT (`A1/01`), with `wValue=0300`, `wIndex=0002` and payload length 8. These setup fields follow the HID mapping and the Argus reference. The SM809 tests ran at the HID API layer. No interrupt I/O is required. See [hid-caps.txt](hid-caps.txt) for direct Windows capabilities, including the separate `MI_01` vendor collection.

## Packet format

The eight-byte plaintext command contains the opcode at index 0, six arguments at indices 1 through 6 and the checksum at index 7. Populate argument 1 with the 1-based profile for select. Use all-zero arguments for query. For commands, the checksum is `(0xFF - sum(first seven bytes)) & 0xFF`.

Encode before the HID call:

1. Permute the plaintext bytes into order `[5, 4, 7, 6, 1, 0, 3, 2]`, using zero-based indices.
2. XOR shuffled positions 1 through 6 with the six ASCII bytes of `FB1570`, in order. The key is corroborated by the installed vendor INI, matched the idle feature buffer, and worked with target readback.
3. Interpret the result as a big-endian unsigned 64-bit word and rotate it left 3 bits, wrapping the top three bits.
4. Add `25 f6 e4 76 47 54 e6 76` position by position modulo 256.
5. Prepend the Windows `00` placeholder.

Decode a reply by removing the placeholder, subtracting the vector modulo 256, rotating right 3, XORing the same positions, then reversing the permutation. The decoded query response ends in zero. Its last byte does not follow the request checksum rule.

## Verified vectors

| Operation | Plaintext (8 bytes) | Windows HID buffer (9 bytes) |
|---|---|---|
| Query selector (SET) | `82 00 00 00 00 00 00 7d` | `00 27 27 dd ff f4 fd 66 76` |
| Select 1 (SET) | `02 01 00 00 00 00 00 fc` | `00 27 2b d5 ff e8 fd 66 76` |
| Select 2 (SET) | `02 02 00 00 00 00 00 fb` | `00 27 2b ad ff 00 fd 66 76` |
| Query response, profile 1 (GET) | `82 01 00 00 00 00 00 00` | `00 27 28 f5 ff ec fd 66 76` |
| Query response, profile 2 (GET) | `82 02 00 00 00 00 00 00` | `00 27 28 f5 ff 04 fd 66 76` |
| Idle buffer (GET) | `00 00 00 00 00 00 00 00` | `00 27 28 f5 ff f0 0d 66 76` |

## Transaction

1. Dynamically enumerate and open the one matching collection.
2. Query with SET_FEATURE `82 …` and immediately GET_FEATURE once. Validate the decoded opcode, selector and zero padding. A later GET without a new query was observed to return the idle buffer. Always send the query again for a fresh read.
3. If the desired profile differs, send one SET_FEATURE `02 n …`.
4. Send a new query and GET_FEATURE. Confirmation comes from the device response. The SET transfer result only confirms transport acceptance. A separate firmware acknowledgement for `02` was unnecessary and was not characterized.

Immediate readback worked both ways. A second independent query about 200 ms later confirmed each selection. There is no required inter-command sleep established by these tests. No startup handshake, save command, output packets, configuration upload, or vendor process was needed. The first query after reconnect also worked without initialization. Selection changes a device-owned index with one argument. The command contains no profile configuration data.

A separate toggle opcode was not investigated. Software can derive the opposite selection with `3 - current`, with normal read/write race considerations. Numeric values are the protocol interface. On the tested unit, slot 1 corresponded to Office and slot 2 to Gaming.

## Persistence and concurrency

The select command carries only the stored slot number. In the measured USB power cycle, profile 2 was active before unplug and the first post-reconnect query returned 1. The observed result establishes loss of the active selection after that power cycle. Incidental nonvolatile writes, the affected memory region, wear leveling and endurance remain unknown. Related firmware is reported to persist some settings without an explicit save command.

A feature response uses device state shared by callers. Serialize each SET/GET pair and each read/select/verify transaction in your process. Avoid concurrent vendor or third-party access. On errors, drop a stale handle, rediscover on reconnection and read existing state before deciding whether another selection is warranted. Automatic retries of a failed write are deliberately absent.
