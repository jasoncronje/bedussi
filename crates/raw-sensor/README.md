# raw-sensor

Decodes the raw sensor data an Eight Sleep Pod hub records, from RAW files or NATS `raw.*` messages, into typed records. It does no I/O beyond `std::io::Read` and `Write` and has no dependencies. It has its own small CBOR codec, so it can tell a record that is still being written apart from a damaged one.

The format is described in [`docs/RESEARCH.md`](../../docs/RESEARCH.md) section 6.

## What it does

- `RawReader` reads a RAW file (CBOR wrappers `{seq, data}`, one after another) from any `Read`. A cut-short last wrapper means "no more yet": the reader keeps the partial bytes and continues if the file grows. `offset()` gives a place to resume from, and `RawReader::resume` starts there.
- `decode_record` decodes one record, such as a NATS message body or a wrapper's `data`. There is no NATS client here.
- `Record` covers `piezo-dual`, `capSense`, `capSense2`, `bedTemp`, `frzTemp` and `log`. Unknown record types, unknown fields, and known fields with unexpected types are kept as raw CBOR values in `extra`. They are never dropped and never an error.
- `RawWriter` and `fixtures` write valid RAW files for tests: a Pod 4 fixture (one piezo per side, `capSense`) and a Pod 5 firmware fixture (`capSense2`).

Bad data inside a complete wrapper (an empty placeholder, a record that does not decode, a wrapper that is not a map) is returned as an entry and reading continues. Bytes that can never be valid CBOR stop the reader with the byte offset, because there is no reliable place to find the next wrapper.

## Not verified on real hardware

- **Piezo byte order.** Samples are `i32`, decoded as little-endian by default (`Options::piezo_byte_order`). free-sleep reads them in the hub CPU's native order, which is little-endian on aarch64. Nobody has documented it.
- **Temperature units.** `bedTemp` and `frzTemp` values look like hundredths of a degree Celsius. They are left as raw numbers.
- **File rotation.** The 15 minutes per file and the `SEQNO.RAW` exception come from free-sleep's code, not from the hub.
- **Meaning of several fields:** `adc`, `gain`, `hu`, `hs`, the `side` id in `bedTemp`, and what each of the eight `capSense2` values measures.

## Try it

```sh
cargo run -j 2 -p raw-sensor --example make_fixture -- pod4 /tmp/pod4.RAW 60
cargo run -j 2 -p raw-sensor --example dump -- /tmp/pod4.RAW
```

`dump` prints one line per entry: time, type and a summary (sample count and min/max for piezo channels, the values for everything else). Options: `--be` for big-endian piezo samples, `--from OFFSET` to resume, `--offsets` to show each entry's byte offset and `seq`, and `-` to read standard input.

## Credit

The record layouts, the placeholder handling and the test cases for truncated wrappers are based on the biometrics code of [free-sleep](https://github.com/throwaway31265/free-sleep) (MIT), read at commit `e517213`: `biometrics/load_raw_files.py`, `raw_records.py`, `data_types.py`, `capacitance.py` and `BIOMETRICS.md`. No code was copied; the Rust here is a new implementation.
