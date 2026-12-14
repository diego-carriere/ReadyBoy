# Minimal libvosk.a Build Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `tools/build_libvosk.sh` compile only the code that ReadyBoy's link actually uses, instead of whole libraries.

**Architecture:** The script still builds the same pinned sources into the same static `vendor/libvosk/libvosk.a`. It now compiles only the members that the linker pulls into `readyboy`. That list was measured on today's full build: starting from the five vosk objects, it is every archive member needed to resolve their symbols, as `ld` does. Kaldi objects are built one by one with Kaldi's own per-directory Makefiles. CLAPACK's few needed C files are compiled directly with `cc` (no more cmake). OpenFst skips its unused far/lookahead extensions. OpenBLAS keeps runtime CPU dispatch, but for 2 kernel families instead of 13.

**Tech Stack:** bash, GNU make, cc/g++, ar; Rust/cargo only to verify.

**Spec:** this file (the user's request: "compile only what ReadyBoy needs"). Measurements made on 2026-12-14 from `vendor/libvosk-build/` (pins unchanged):

| Part | Compiled today | Pulled by the link | After this plan |
|---|---|---|---|
| Kaldi lib objects | ~230 (19 libs incl. chain, nnet2) | 107 | 107 |
| CLAPACK (lapack + blas + f2c) | ~1,760 C files + arithchk | 72 | 72 |
| OpenFst | 19 objects | 10 | 14 (lib + ngram) |
| OpenBLAS (`DYNAMIC_ARCH`, 13 cores × ~557 kernels) | 8,229 objects | dispatch table pulls all | ~2,700 (PRESCOTT + NEHALEM + HASWELL) |

## Global Constraints

- Same pins (`VOSK_API`, `KALDI`, `OPENBLAS`, `CLAPACK`, `OPENFST`), same compiler flags per part (Kaldi `-O3` sed, CLAPACK `-std=gnu17 -fPIC -DNO_BLAS_WRAP` with no `-O`, as its cmake build had), same output path and archive name.
- `libvosk.a` stays static: `build.rs` unchanged, `ldd target/release/readyboy` shows no vosk.
- Everything written into the project is English. The user's uncommitted edits to `README.md` and `CLAUDE.md` must be kept: edit on top of them, and never `git checkout`/`stash` them.
- No new dependency. cmake is no longer needed: remove it from the script's tool check and from the README prerequisites.

## Review Focus

1. **Re-run over the old work tree:** without a recipe change in `STAMP`, the stage guards would see the old full outputs and skip the new recipe. Add `RECIPE=minimal-1` to `STAMP` (the existing wipe logic then rebuilds from scratch). Checked in Task 1, step 5.
2. **A missing member:** the link fails with `undefined reference`, loudly. Checked by `cargo build --release` and `cargo test --no-run` (Task 1, step 6).
3. **A CPU without AVX2** (old or low-end school PCs) gets the NEHALEM kernels: check the corpus with `OPENBLAS_CORETYPE=NEHALEM` (Task 2, step 2).
4. **Kernel change on this machine** (today it runs SKYLAKEX kernels, afterwards HASWELL): floating-point results may move by a clip. Compare the corpus against the old library kept aside (Task 2).
5. **Two objects with the same basename** in one `ar -M` archive: none today among the ADDMOD objects (checked). CLAPACK objects go into their own archives, so f2c `util.o` never meets another `util.o`.

---

### Task 1: Prune the build script and rebuild

**Files:**
- Modify: `tools/build_libvosk.sh`
- Copy this plan to: `docs/superpowers/plans/2026-12-14-libvosk-minimal-build.md`

**Interfaces:**
- Produces: `vendor/libvosk/libvosk.a` (same path, same exported `vosk_*` symbols), and a backup of the old one at `vendor/libvosk-full/libvosk.a` (git-ignored through `/vendor/`) for Task 2.

- [ ] **Step 1: Keep the current library and its scores as a baseline**

```sh
mkdir -p vendor/libvosk-full && cp vendor/libvosk/libvosk.a vendor/libvosk-full/
cargo test --release vosk_engine::tests::corpus_meets_the_criteria -- --ignored --nocapture --test-threads=1 2>&1 | tee corpus-full.txt
```
Expected: PASS. Keep the printed scores.

- [ ] **Step 2: Edit `tools/build_libvosk.sh`**

1. Tool check: drop `cmake`. Header comment, "Deviations": add one line each: only the archive members the readyboy link pulls are compiled (lists below, measured on the full build of commit f61e520); OpenBLAS dispatches between NEHALEM and HASWELL kernels only; OpenFst without far/lookahead.
2. `STAMP`: add `RECIPE=minimal-1`, i.e. `STAMP="$WORK minimal-1 $VOSK_API …"`.
3. OpenBLAS: add `DYNAMIC_LIST="NEHALEM HASWELL"` to the build `make` line (keep `DYNAMIC_ARCH=1 TARGET=NEHALEM` and the rest). OpenBLAS 0.3.20's `dynamic.c` maps Zen/SkylakeX/Cooperlake to HASWELL and SandyBridge to NEHALEM when they are not listed.
4. CLAPACK: replace the cmake block. Under the same guard (`libf2c.a` missing), compile each listed file with `cc -std=gnu17 -fPIC -DNO_BLAS_WRAP -I"$T/clapack/INCLUDE"` (f2c files also `-I"$T/clapack/F2CLIBS/libf2c"`; none of the 21 needs the generated `arith.h`) into `$T/clapack/obj/<lib>/`. Then `ar rcs` them into `$T/OpenBLAS/install/lib/{liblapack,libblas,libf2c}.a`, so that the final `ar -M` block keeps its ADDLIB lines. Lists (paths relative to `$T/clapack`, `.c` omitted):
   - lapack: `SRC/{dgetf2,dgetrf,dgetri,dlaswp,dsptrf,dsptri,dtptri,dtrti2,dtrtri,ieeeck,ilaenv,iparmq,sgetf2,sgetrf,sgetri,slaswp,ssptrf,ssptri,stptri,strti2,strtri}`, `INSTALL/{dlamch,slamch}`
   - blas: `BLAS/SRC/{dcopy,ddot,dgemm,dgemv,dger,dscal,dspmv,dspr,dswap,dtpmv,dtrmm,dtrmv,dtrsm,idamax,isamax,scopy,sdot,sgemm,sgemv,sger,sscal,sspmv,sspr,sswap,stpmv,strmm,strmv,strsm}`
   - f2c: `F2CLIBS/libf2c/{close,ctype,endfile,err,exit_,f77_aloc,fmt,fmtlib,i_nint,open,pow_di,pow_ri,s_cat,s_cmp,s_copy,sfe,sig_die,util,wref,wrtfmt,wsfe}`
5. OpenFst configure: remove `--enable-far --enable-lookahead-fsts` (keep `--enable-ngram-fsts`; Kaldi links only `libfst.a` and `libfstngram.a`).
6. Kaldi: replace `make -C "$K/src" -j "$JOBS" online2 rnnlm` with one `KALDI_OBJS` array of `dir/name` entries, `base` first (base's Makefile generates `base/version.h`, which `kaldi-error.cc` includes). For each directory, in order: `make -C "$K/src/$dir" -j "$JOBS" <its names>.o`. In the `ar -M` block, replace the `LIBS` ADDLIB loop with `ADDMOD "$K/src/$entry.o"` for each entry, and delete the `LIBS` array. List (107):
   - `base`: io-funcs kaldi-error kaldi-math kaldi-utils
   - `matrix`: compressed-matrix kaldi-matrix kaldi-vector matrix-functions optimization packed-matrix qr sp-matrix sparse-matrix srfft tp-matrix
   - `util`: kaldi-holder kaldi-io kaldi-semaphore kaldi-table kaldi-thread parse-options simple-io-funcs text-utils
   - `cudamatrix`: cu-array cu-block-matrix cu-math cu-matrix cu-packed-matrix cu-rand cu-sp-matrix cu-sparse-matrix cu-vector
   - `tree`: cluster-utils clusterable-classes
   - `gmm`: diag-gmm diag-gmm-normal full-gmm full-gmm-normal
   - `transform`: cmvn
   - `feat`: feature-fbank feature-functions feature-mfcc feature-plp feature-window mel-computations online-feature pitch-functions resample
   - `hmm`: hmm-topology posterior transition-model
   - `fstext`: kaldi-fst-io
   - `lat`: compose-lattice-pruned determinize-lattice-pruned lattice-functions minimize-lattice push-lattice sausages word-align-lattice
   - `lm`: arpa-file-parser const-arpa-lm
   - `decoder`: grammar-fst lattice-faster-decoder lattice-faster-online-decoder lattice-incremental-decoder lattice-incremental-online-decoder
   - `ivector`: ivector-extractor
   - `nnet3`: am-nnet-simple attention convolution decodable-online-looped decodable-simple-looped natural-gradient-online nnet-analyze nnet-attention-component nnet-combined-component nnet-common nnet-compile nnet-compile-looped nnet-compile-utils nnet-component-itf nnet-computation nnet-computation-graph nnet-compute nnet-convolutional-component nnet-descriptor nnet-diagnostics nnet-example nnet-example-utils nnet-general-component nnet-graph nnet-nnet nnet-normalize-component nnet-optimize nnet-optimize-utils nnet-parse nnet-simple-component nnet-tdnn-component nnet-training nnet-utils
   - `rnnlm`: rnnlm-compute-state rnnlm-lattice-rescoring rnnlm-utils
   - `online2`: online-endpoint online-ivector-feature online-nnet2-feature-pipeline online-nnet3-incremental-decoding

   (`chain` and `nnet2` are no longer compiled at all.) Kaldi's `configure` only checks `libopenblas.a`, so it still runs after the OpenBLAS stage, unchanged.

- [ ] **Step 3: Rebuild from scratch, timed**

Run: `time tools/build_libvosk.sh 2>&1 | tail -5`
Expected: `built …/vendor/libvosk/libvosk.a`. The old work tree is wiped because `STAMP` changed. Note the wall time for the user.

- [ ] **Step 4: Count what was compiled**

Run: `find vendor/libvosk-build -name '*.o' | wc -l` and `ar t vendor/libvosk-build/kaldi/tools/OpenBLAS/install/lib/libopenblas.a | wc -l`
Expected: OpenBLAS ~2,700 (was 8,229); no `.o` under `kaldi/src/chain` or `kaldi/src/nnet2`; 72 under `clapack/obj`.

- [ ] **Step 5: A re-run is a no-op**

Run: `time tools/build_libvosk.sh 2>&1 | tail -1`
Expected: `built …`, in about the time of the vosk-objects make plus `ar` (no recompilation).

- [ ] **Step 6: Link and static checks**

Run: `cargo build --release && cargo test && cargo clippy --all-targets && ldd target/release/readyboy | grep -c vosk`
Expected: build and tests pass, clippy clean, `0` (no vosk in ldd). Then `ALSA_CONFIG_PATH=/dev/null target/release/readyboy` starts (close it).

- [ ] **Step 7: Commit**

Copy this plan to `docs/superpowers/plans/2026-12-14-libvosk-minimal-build.md`.
```sh
git add tools/build_libvosk.sh docs/superpowers/plans/2026-12-14-libvosk-minimal-build.md
git commit -m "Compile only the libvosk.a members the link pulls"
```

### Task 2: Check the speech results, update the docs

**Files:**
- Modify: `README.md` (prerequisites: drop `cmake`; the "This takes a long time" sentence: give the new wall time from Task 1 step 3)
- Modify: `CLAUDE.md` (the `tools/build_libvosk.sh` line in Commands: say it compiles only the members the link pulls; nothing else)

**Interfaces:**
- Consumes: `vendor/libvosk/libvosk.a` (new), `vendor/libvosk-full/libvosk.a` (old), and the baseline scores of Task 1, step 1.

- [ ] **Step 1: Corpus with the new library**

Run: `cargo test --release vosk_engine::tests::corpus_meets_the_criteria -- --ignored --nocapture --test-threads=1`
Expected: PASS, with scores equal to the baseline or within one clip. If a single clip differs, rerun both libraries with `READYBOY_DITHER_SEED=2` and `3` (CLAUDE.md: a one-clip difference can be dither). The old library is used through `VOSK_LIB_DIR=vendor/libvosk-full`.

- [ ] **Step 2: Corpus with the fallback kernels (CPU without AVX2)**

Run: `OPENBLAS_CORETYPE=NEHALEM cargo test --release vosk_engine::tests::corpus_meets_the_criteria -- --ignored --nocapture --test-threads=1`
Expected: PASS, same criteria.

- [ ] **Step 3: Update README.md and CLAUDE.md as listed above, on top of the user's uncommitted edits**

- [ ] **Step 4: Do not commit the doc edits**

`README.md` and `CLAUDE.md` already hold the user's own uncommitted changes, and committing would take those too. Leave the docs in the working tree and tell the user. Then `rm -r vendor/libvosk-full` once the user is satisfied.

## Outcome (2026-12-14)

- Full rebuild from scratch: 13 min 20 s on 8 threads; a re-run recompiles nothing (22 s). `libvosk.a`: 94 MB to 39 MB. OpenBLAS objects: 8,229 to 2,655; 107 Kaldi objects (no `chain`, no `nnet2`); 72 CLAPACK files; no cmake.
- Corpus scores identical with the old and the new library (dev 130/140, test 125/139, no false positives, same median delays). The test corpus is at 89.9 %, just under the 90 % criterion, with the old library too, so that assertion fails independently of this change.
- `OPENBLAS_CORETYPE=NEHALEM` (the fallback for a CPU without AVX2) doubles the decoding time: feed p99 about 44 to 51 ms against the 40 ms limit of the corpus test, with the old library as well (47.7 ms). Not caused by the pruning.
- The link failure seen with the distribution's rustc 1.93 (`undefined reference` to libstdc++ symbols) was a link-order problem: `build.rs` now declares `static=vosk` before `stdc++`.
