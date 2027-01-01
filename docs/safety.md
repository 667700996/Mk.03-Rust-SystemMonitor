# Signals and damaged files

This page is the long version of two sections of the README, both about what omni does when things are no longer as they were: a process that is not the one you chose any more, and a file that is not the one that was written. How omni keeps a process that it has paused from staying stopped is in [Experiments](cause.md#experiments) and [Lulls](habits.md#lulls).

- [Signals that guard against PID reuse](#signals-that-guard-against-pid-reuse)
- [Reading a damaged file](#reading-a-damaged-file)

## Signals that guard against PID reuse

<sub>In short: [README](../README.md#signals-that-guard-against-pid-reuse)</sub>

The path of a signal, from the key press to its outcome:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","actorBkg":"#252C4A","actorBorder":"#8088A6","actorTextColor":"#FFFFFF","actorLineColor":"#8088A6","signalColor":"#8088A6","signalTextColor":"#1C2333","labelBoxBkgColor":"#4B5580","labelBoxBorderColor":"#8088A6","labelTextColor":"#FFFFFF","loopTextColor":"#1C2333","noteBkgColor":"#252C4A","noteTextColor":"#FFFFFF","noteBorderColor":"#8088A6","activationBkgColor":"#0E7490","activationBorderColor":"#5EE7FF","sequenceNumberColor":"#0B0D17","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"sequence":{"wrap":true,"messageFontSize":14,"noteFontSize":14,"actorFontSize":14,"width":150,"actorMargin":40,"messageMargin":40},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.messageText,.loopText,.loopText tspan,.sectionTitle,.sectionTitle tspan{stroke:#FBFAF7 !important;stroke-width:9px !important;paint-order:stroke !important;stroke-linejoin:round !important}rect.rect{stroke:#D5D9E6;rx:12px}@media (prefers-color-scheme:dark){.messageText,.loopText,.loopText tspan,.sectionTitle,.sectionTitle tspan{fill:#FFFFFF !important;stroke:#0F121F !important}rect.rect{fill:#0F121F !important;stroke:#2E3550}}","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
sequenceDiagram
    accTitle: Signalling the process you chose
    accDescr: You press x on a row. The model captures its PID and start time in a signal prompt, only in live mode. Pressing y or Shift+K sends an effect to the runtime, which calls signal::terminate. signal::terminate refreshes that PID and compares the start time. If it still matches, SIGTERM or SIGKILL is sent and the outcome is Delivered or Denied. Otherwise the outcome is Gone and nothing is sent. The outcome is shown in the footer, and a delivered signal is also written to the event journal.
    participant U as You
    participant M as Model
    participant R as Runtime
    participant K as signal
    participant OS as Operating system
    rect rgb(251, 250, 247)
        U->>M: key x (selected row)
        M->>M: Mode::Confirm<br/>target = pid 4242,<br/>start 1766390400
        U->>M: y, or Shift+K for SIGKILL
        M-->>R: Effect::Signal(target, Graceful or Forceful)
        R->>K: terminate(key, how)
        K->>OS: refresh pid 4242,<br/>read its start time
        alt same start time
            K->>OS: SIGTERM (SIGKILL for Shift+K)
            K-->>R: Delivered or Denied
        else gone or reused
            K-->>R: Gone, nothing sent
        end
        R->>M: Msg::Signalled(outcome) to the footer, also to the journal if Delivered
    end
```

<sub>`Model` and the runtime are `omni-tui`'s; `signal` is `omni-collect`'s.</sub>

**Why.** PIDs are reused. Between choosing a process and confirming the kill, the original can exit
and an unrelated process can receive its number.

**Principle.** A process's identity is `ProcessKey { pid, start_time }`. The signal prompt
captures that key when it opens, so neither a re-sort nor a new process can redirect the signal, and
[`signal::terminate`](../crates/omni-collect/src/signal.rs) re-reads the start time immediately before
signalling. The prompt opens only on a live view, never while time travelling, in `--demo` or in
`--replay`, because the
row on screen might no longer exist, or might never have existed on this machine.

**Cost.** One single-PID refresh by `sysinfo` just before the signal; nothing on the sampling path.

**Tests.** `only_signals_the_original_process` (Unix) spawns a child and checks that an impostor key
with the same PID but another start time gets `Gone`; `kill_flow_targets_the_process_chosen_before_the_resort`
and `signals_are_refused_outside_live_mode`, which tries only replay mode, cover the reducer. No test opens the prompt
while time travelling: removing that refusal passes the suite.

**Limits.** The check narrows the race rather than closing it: start times have one-second
resolution, and the comparison and the signal are two system calls apart.

## Reading a damaged file

<sub>In short: [README](../README.md#reading-a-damaged-file)</sub>

Damage costs what it hits, and at most the samples from there to the next key frame, ten minutes at one a second. The reader steps over it, goes on at the next intact key and says what is missing. In version 1, where each frame needs the one before it, reading ends at the damage. A damaged header makes the reader reject the whole file. The checks, from the signature to the end of the file:

```mermaid
%%{init: {"theme":"base","themeVariables":{"fontSize":"14px","primaryColor":"#252C4A","primaryTextColor":"#FFFFFF","primaryBorderColor":"#8B93B0","secondaryColor":"#4B5580","secondaryTextColor":"#FFFFFF","secondaryBorderColor":"#5B6482","tertiaryColor":"#2E3550","tertiaryTextColor":"#FFFFFF","tertiaryBorderColor":"#5B6482","mainBkg":"#252C4A","nodeBorder":"#8B93B0","nodeTextColor":"#FFFFFF","lineColor":"#8088A6","textColor":"#707893","titleColor":"#707893","clusterBkg":"#8B93B01F","clusterBorder":"#8088A6","edgeLabelBackground":"#5B6482","fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"},"themeCSS":".node *,.cluster *,.actor,.note,.labelBox{filter:none !important}.node rect,rect.actor,rect.note,.cluster rect{rx:8px;ry:8px}.cluster-label p{color:#FFFFFF !important;background:#4B5580 !important;margin:0 !important;border-radius:4px;padding:0 6px}.cluster-label span{color:#FFFFFF !important}.labelBkg{background:transparent !important}.edgeLabel p{padding:2px 8px !important;border-radius:10px !important;line-height:1.35 !important;font-size:13px !important;border:1px solid #8B93B0 !important}","flowchart":{"wrappingWidth":360,"nodeSpacing":28,"rankSpacing":36,"padding":10},"fontFamily":"JetBrains Mono, Menlo, Consolas, monospace"}}%%
flowchart TB
    accTitle: Reading a damaged file
    accDescr: Opening checks the signature and version, then the header frame, failing with NotARecording, UnsupportedVersion or Header. Each frame is then read as length, payload and CRC. A good frame yields a snapshot, and the loop ends Clean when no bytes are left. If a frame is damaged, the reader looks for the next intact key frame, notes a hole and goes on there. If there is none, or the file is of version 1, it ends as Truncated when bytes ran out or Corrupt otherwise.
    open(["RecordingReader::new(bytes)"]) --> magic{"signature and<br/>version?"}
    magic -->|"no signature"| e1["OpenError::<br/>NotARecording"]:::bad
    magic -->|"other version"| e2["OpenError::<br/>UnsupportedVersion"]:::bad
    magic -->|"ok"| hdr{"header frame<br/>CRC and decode?"}
    hdr -->|"fails"| e3["OpenError::Header"]:::bad
    hdr -->|"ok"| next{"bytes left?"}
    next -->|"none"| clean["Tail::Clean"]:::outcome
    next -->|"yes"| frame["length, sample, CRC"]
    frame -->|"ok"| yield["yield Snapshot"]:::outcome
    yield --> next
    frame -->|"anything wrong ¹"| key{"an intact key<br/>further on?"}
    key -->|"yes"| hole["note a hole,<br/>go on there"]:::io
    hole --> next
    key -->|"no, or<br/>version 1"| over["Tail::Truncated or<br/>Tail::Corrupt"]:::bad
    classDef io fill:#0F121F,stroke:#5EE7FF,color:#FFFFFF,stroke-width:2px
    classDef bad fill:#BE123C,stroke:#FF4D6D,color:#FFFFFF
    classDef outcome fill:#1D4ED8,stroke:#5EE7FF,color:#FFFFFF
```

<sub>Every step is the `omni-collect` reader; blue marks a yielded frame and a clean end, a cyan outline a
hole and red an error.</sub>

<sub>¹ The end is `Truncated` if the reader ran out of bytes and `Corrupt` otherwise. That is about the last frame it tried, not about the cause: the CRC does not cover the length in front of a frame, so a damaged length that points past the end of the file looks like a file cut short
([Known limits](../README.md#limit-truncated)).</sub>

What is missing is never passed over in silence. `--inspect` lists every hole, a replay notes the damage in its journal, `--check` answers "cannot tell" (status 2) instead of "kept" if a hole might hide a broken law, and `--repack` ends with an error and the advice to keep the damaged original.

The reader also bounds every count before it allocates anything: in version 1 by the bytes that remain, in version 2, where a byte can hold a thousand processes, by a fixed limit of 2¹⁸. [The checks, in order](omni-format.md#the-decoders-checks-in-order) lists them, with the reason for the `0x89` byte.
