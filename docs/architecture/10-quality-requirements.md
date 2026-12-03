# Quality requirements

Each quality goal of [section 1](./01-introduction-and-goals) has a test that
proves it. The suites run in CI; [Development](/help/development#verifying-a-change)
has the commands.

| ID  | Quality         | Scenario                                                             | Measure                                                                                       | Source                                                            |
| --- | --------------- | -------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| Q1  | One trace       | A page span calls a command through `tracedInvoke`                   | The command's span continues the page's trace, and the page's span keeps its id               | `tests/end_to_end.rs`                                             |
| Q2  | Volume          | A command logs `INFO`, then `ERROR`                                  | The `INFO` stays home until the `ERROR`, then arrives as the breadcrumb record just before it | `tests/end_to_end.rs`                                             |
| Q3  | Bounded quit    | The collector holds connections open and never answers               | Shutdown takes about two seconds                                                              | `pipeline::tests::shutdown_against_a_silent_collector_is_bounded` |
| Q4  | One wire format | The TypeScript producer or the Rust consumer changes the span format | One suite goes red                                                                            | `fixtures/wire-span.json`                                         |

With the bounded shutdown replaced by a plain `shutdown()`, the Q3 test fails
at 10.0 seconds. This was checked by hand when the test was written.
