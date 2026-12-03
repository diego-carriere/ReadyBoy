#!/usr/bin/env bash
# Builds a static libvosk.a (vosk-api v0.3.45) for build.rs to link.
# Usage: tools/build_libvosk.sh [out_dir]   (default: vendor/libvosk)
# Reproduces natively vosk-api v0.3.45's travis/Dockerfile.manylinux, with every source pinned.
# Deviations: shared libraries are not built (NO_SHARED=1, --disable-shared), only the archives are linked.
# Work tree: vendor/libvosk-build/ (never /tmp, which is a small tmpfs here). Re-running resumes,
# unless a pin or the work tree's path changed: then it starts from scratch.
set -euo pipefail
OUT=$(realpath -m "${1:-$(dirname "$0")/../vendor/libvosk}")
cd "$(dirname "$0")/.."

missing=()
for t in git g++ make cmake autoconf automake libtoolize; do command -v "$t" >/dev/null || missing+=("$t"); done
if [ ${#missing[@]} -gt 0 ]; then
    echo "build_libvosk.sh: missing tools: ${missing[*]} (libtoolize comes with libtool)" >&2
    exit 1
fi

WORK=$PWD/vendor/libvosk-build
K=$WORK/kaldi
T=$K/tools
case "$WORK$OUT" in
    *[[:space:]]*) echo "build_libvosk.sh: paths with spaces are not supported (ar -M cannot quote them): $WORK, $OUT" >&2; exit 1 ;;
esac
VOSK_API=cf2560c9f8a49d3d366b433fdabd78c518231bec  # tag v0.3.45
# The kaldi, openfst and clapack heads add only compiler fixes over the 2022 revisions v0.3.45 was built from.
KALDI=bc5baf14231660bd50b7d05788865b4ac6c34481     # branch vosk
OPENBLAS=0b678b19dc03f2a999d6e038814c4c50b9640a4e  # tag v0.3.20
CLAPACK=f4e1647de96343fb20eea08a9d4f0e0d04c31c51   # tag v3.2.1
OPENFST=18e94e63870ebcf79ebb42b7035cd3cb626ec090   # branch master
# The stage guards below only check that outputs exist, and Kaldi's kaldi.mk holds absolute paths.
STAMP="$WORK $VOSK_API $KALDI $OPENBLAS $CLAPACK $OPENFST"
[ "$(cat "$WORK/stamp" 2>/dev/null)" = "$STAMP" ] || rm -rf "$WORK"
# Kaldi's -O3 units take up to ~1.5 GB each: cap the jobs by free memory.
JOBS=${JOBS:-$(awk -v n="$(nproc)" '/MemAvailable/ { j = int($2 / 1500000); print (j < 1 ? 1 : (j > n ? n : j)) }' /proc/meminfo)}
export TMPDIR=$WORK/tmp  # the compilers' temporary files too
mkdir -p "$WORK" "$OUT" "$TMPDIR"
echo "$STAMP" > "$WORK/stamp"

# fetch <dir> <url> <commit>: a shallow checkout of exactly that commit.
fetch() {
    [ "$(git -C "$1" rev-parse HEAD 2>/dev/null)" = "$3" ] && return
    [ -d "$1/.git" ] || { git init -q "$1"; git -C "$1" remote add origin "$2"; }
    git -C "$1" fetch -q --depth 1 origin "$3"
    git -C "$1" checkout -q --force "$3"
}
fetch "$WORK/vosk-api" https://github.com/alphacep/vosk-api "$VOSK_API"
fetch "$K" https://github.com/alphacep/kaldi "$KALDI"
fetch "$T/OpenBLAS" https://github.com/xianyi/OpenBLAS "$OPENBLAS"
fetch "$T/clapack" https://github.com/alphacep/clapack "$CLAPACK"
fetch "$T/openfst" https://github.com/alphacep/openfst "$OPENFST"

if [ ! -f "$T/OpenBLAS/install/lib/libopenblas.a" ]; then
    make -C "$T/OpenBLAS" ONLY_CBLAS=1 DYNAMIC_ARCH=1 TARGET=NEHALEM USE_LOCKING=1 USE_THREAD=0 NO_SHARED=1 all
    make -C "$T/OpenBLAS" NO_SHARED=1 PREFIX="$T/OpenBLAS/install" install
fi

if [ ! -f "$T/OpenBLAS/install/lib/libf2c.a" ]; then
    mkdir -p "$T/clapack/BUILD"
    (cd "$T/clapack/BUILD" && cmake -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DCMAKE_C_FLAGS=-std=gnu17 .. && make -j "$JOBS" lapack blas f2c)
    find "$T/clapack/BUILD" -name "*.a" -exec cp -t "$T/OpenBLAS/install/lib" {} +
fi

if [ ! -f "$T/openfst/lib/libfst.a" ]; then
    (cd "$T/openfst" && autoreconf -i \
        && CFLAGS="-g -O3" ./configure --prefix="$T/openfst" --enable-static --disable-shared --enable-far \
            --enable-ngram-fsts --enable-lookahead-fsts --with-pic --disable-bin \
        && make -j "$JOBS" && make install)
fi

if [ ! -f "$K/src/kaldi.mk" ]; then
    # Its OpenBLAS check wants libopenblas.so (skipped by NO_SHARED) but it links libopenblas.a anyway.
    sed -i 's:\$OPENBLASROOT/lib/libopenblas\.so \]:$OPENBLASROOT/lib/libopenblas.a ]:' "$K/src/configure"
    (cd "$K/src" && ./configure --mathlib=OPENBLAS_CLAPACK --static --use-cuda=no && sed -i 's: -O1 : -O3 :g' kaldi.mk)
fi
make -C "$K/src" -j "$JOBS" online2 rnnlm

# The vosk objects, with vosk-api's own Makefile flags; the archive replaces its final --shared link.
VOSK_OBJS=(recognizer.o language_model.o model.o spk_model.o vosk_api.o)
make -C "$WORK/vosk-api/src" KALDI_ROOT="$K" -j "$JOBS" "${VOSK_OBJS[@]}"
LIBS=(online2/kaldi-online2.a decoder/kaldi-decoder.a ivector/kaldi-ivector.a gmm/kaldi-gmm.a tree/kaldi-tree.a
    feat/kaldi-feat.a lat/kaldi-lat.a lm/kaldi-lm.a rnnlm/kaldi-rnnlm.a hmm/kaldi-hmm.a nnet3/kaldi-nnet3.a
    transform/kaldi-transform.a cudamatrix/kaldi-cudamatrix.a matrix/kaldi-matrix.a fstext/kaldi-fstext.a
    util/kaldi-util.a base/kaldi-base.a)
rm -f "$OUT/libvosk.a"
{
    echo "CREATE $OUT/libvosk.a"
    for o in "${VOSK_OBJS[@]}"; do echo "ADDMOD $WORK/vosk-api/src/$o"; done
    for a in "${LIBS[@]}"; do echo "ADDLIB $K/src/$a"; done
    for a in "$T/openfst/lib/libfst.a" "$T/openfst/lib/libfstngram.a"; do echo "ADDLIB $a"; done
    for a in libopenblas.a liblapack.a libblas.a libf2c.a; do echo "ADDLIB $T/OpenBLAS/install/lib/$a"; done
    echo SAVE
    echo END
} | ar -M
strip -g "$OUT/libvosk.a"
nm -g "$OUT/libvosk.a" 2>/dev/null | grep ' T vosk_recognizer_new' >/dev/null  # not grep -q: nm would die of SIGPIPE under pipefail
echo "built $OUT/libvosk.a"
