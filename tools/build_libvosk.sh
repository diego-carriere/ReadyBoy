#!/usr/bin/env bash
# Builds a static libvosk.a (vosk-api v0.3.45) for build.rs to link.
# Usage: tools/build_libvosk.sh [out_dir]   (default: vendor/libvosk)
# Reproduces natively vosk-api v0.3.45's travis/Dockerfile.manylinux, with every source pinned.
# Deviations: shared libraries are not built (NO_SHARED=1, --disable-shared), only the archives are linked.
# Only the archive members the readyboy link pulls are compiled (lists below, measured on the full build of
# commit f61e520): a member missing from them fails the cargo link with an undefined reference.
# OpenBLAS dispatches between NEHALEM and HASWELL kernels only (plus PRESCOTT), not every x86-64 core.
# OpenFst is built without its far and lookahead extensions, which Kaldi does not link.
# Work tree: vendor/libvosk-build/ (never /tmp, which is a small tmpfs here). Re-running resumes,
# unless a pin, the recipe or the work tree's path changed: then it starts from scratch.
set -euo pipefail
OUT=$(realpath -m "${1:-$(dirname "$0")/../vendor/libvosk}")
cd "$(dirname "$0")/.."

missing=()
for t in git g++ make autoconf automake libtoolize; do command -v "$t" >/dev/null || missing+=("$t"); done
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
STAMP="$WORK minimal-1 $VOSK_API $KALDI $OPENBLAS $CLAPACK $OPENFST"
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
    make -C "$T/OpenBLAS" ONLY_CBLAS=1 DYNAMIC_ARCH=1 DYNAMIC_LIST="NEHALEM HASWELL" TARGET=NEHALEM USE_LOCKING=1 USE_THREAD=0 NO_SHARED=1 all
    make -C "$T/OpenBLAS" NO_SHARED=1 PREFIX="$T/OpenBLAS/install" install
fi

# The CLAPACK files the link pulls, compiled with the flags of its cmake build (which set no -O).
LAPACK=(SRC/{dgetf2,dgetrf,dgetri,dlaswp,dsptrf,dsptri,dtptri,dtrti2,dtrtri,ieeeck,ilaenv,iparmq,sgetf2,sgetrf,sgetri}
    SRC/{slaswp,ssptrf,ssptri,stptri,strti2,strtri} INSTALL/{dlamch,slamch})
BLAS=(BLAS/SRC/{dcopy,ddot,dgemm,dgemv,dger,dscal,dspmv,dspr,dswap,dtpmv,dtrmm,dtrmv,dtrsm,idamax,isamax,scopy,sdot}
    BLAS/SRC/{sgemm,sgemv,sger,sscal,sspmv,sspr,sswap,stpmv,strmm,strmv,strsm})
F2C=(F2CLIBS/libf2c/{close,ctype,endfile,err,exit_,f77_aloc,fmt,fmtlib,i_nint,open,pow_di,pow_ri,s_cat,s_cmp,s_copy}
    F2CLIBS/libf2c/{sfe,sig_die,util,wref,wrtfmt,wsfe})
# clapack_lib <name> <source>...: compiles them into $T/OpenBLAS/install/lib/lib<name>.a.
clapack_lib() {
    local name=$1 o=$T/clapack/obj/$1 f
    shift
    mkdir -p "$o"
    for f in "$@"; do
        cc -std=gnu17 -fPIC -DNO_BLAS_WRAP -I"$T/clapack/INCLUDE" -I"$T/clapack/F2CLIBS/libf2c" \
            -c "$T/clapack/$f.c" -o "$o/${f##*/}.o"
    done
    rm -f "$T/OpenBLAS/install/lib/lib$name.a"
    ar rcs "$T/OpenBLAS/install/lib/lib$name.a" "$o"/*.o
}
if [ ! -f "$T/OpenBLAS/install/lib/libf2c.a" ]; then
    clapack_lib lapack "${LAPACK[@]}"
    clapack_lib blas "${BLAS[@]}"
    clapack_lib f2c "${F2C[@]}"
fi

if [ ! -f "$T/openfst/lib/libfst.a" ]; then
    (cd "$T/openfst" && autoreconf -i \
        && CFLAGS="-g -O3" ./configure --prefix="$T/openfst" --enable-static --disable-shared \
            --enable-ngram-fsts --with-pic --disable-bin \
        && make -j "$JOBS" && make install)
fi

if [ ! -f "$K/src/kaldi.mk" ]; then
    # Its OpenBLAS check wants libopenblas.so (skipped by NO_SHARED) but it links libopenblas.a anyway.
    sed -i 's:\$OPENBLASROOT/lib/libopenblas\.so \]:$OPENBLASROOT/lib/libopenblas.a ]:' "$K/src/configure"
    (cd "$K/src" && ./configure --mathlib=OPENBLAS_CLAPACK --static --use-cuda=no && sed -i 's: -O1 : -O3 :g' kaldi.mk)
fi
# The Kaldi objects the link pulls, as dir/name; base first: its Makefile generates base/version.h.
KALDI_OBJS=(base/{io-funcs,kaldi-error,kaldi-math,kaldi-utils}
    matrix/{compressed-matrix,kaldi-matrix,kaldi-vector,matrix-functions,optimization,packed-matrix,qr,sp-matrix}
    matrix/{sparse-matrix,srfft,tp-matrix}
    util/{kaldi-holder,kaldi-io,kaldi-semaphore,kaldi-table,kaldi-thread,parse-options,simple-io-funcs,text-utils}
    cudamatrix/{cu-array,cu-block-matrix,cu-math,cu-matrix,cu-packed-matrix,cu-rand,cu-sp-matrix,cu-sparse-matrix}
    cudamatrix/cu-vector
    tree/{cluster-utils,clusterable-classes}
    gmm/{diag-gmm,diag-gmm-normal,full-gmm,full-gmm-normal}
    transform/cmvn
    feat/{feature-fbank,feature-functions,feature-mfcc,feature-plp,feature-window,mel-computations,online-feature}
    feat/{pitch-functions,resample}
    hmm/{hmm-topology,posterior,transition-model}
    fstext/kaldi-fst-io
    lat/{compose-lattice-pruned,determinize-lattice-pruned,lattice-functions,minimize-lattice,push-lattice,sausages}
    lat/word-align-lattice
    lm/{arpa-file-parser,const-arpa-lm}
    decoder/{grammar-fst,lattice-faster-decoder,lattice-faster-online-decoder,lattice-incremental-decoder}
    decoder/lattice-incremental-online-decoder
    ivector/ivector-extractor
    nnet3/{am-nnet-simple,attention,convolution,decodable-online-looped,decodable-simple-looped,natural-gradient-online}
    nnet3/{nnet-analyze,nnet-attention-component,nnet-combined-component,nnet-common,nnet-compile,nnet-compile-looped}
    nnet3/{nnet-compile-utils,nnet-component-itf,nnet-computation,nnet-computation-graph,nnet-compute}
    nnet3/{nnet-convolutional-component,nnet-descriptor,nnet-diagnostics,nnet-example,nnet-example-utils}
    nnet3/{nnet-general-component,nnet-graph,nnet-nnet,nnet-normalize-component,nnet-optimize,nnet-optimize-utils}
    nnet3/{nnet-parse,nnet-simple-component,nnet-tdnn-component,nnet-training,nnet-utils}
    rnnlm/{rnnlm-compute-state,rnnlm-lattice-rescoring,rnnlm-utils}
    online2/{online-endpoint,online-ivector-feature,online-nnet2-feature-pipeline,online-nnet3-incremental-decoding})
for d in $(printf '%s\n' "${KALDI_OBJS[@]%/*}" | uniq); do
    objs=()
    for e in "${KALDI_OBJS[@]}"; do [ "${e%/*}" = "$d" ] && objs+=("${e#*/}.o"); done
    make -C "$K/src/$d" -j "$JOBS" "${objs[@]}"
done

# The vosk objects, with vosk-api's own Makefile flags; the archive replaces its final --shared link.
VOSK_OBJS=(recognizer.o language_model.o model.o spk_model.o vosk_api.o)
make -C "$WORK/vosk-api/src" KALDI_ROOT="$K" -j "$JOBS" "${VOSK_OBJS[@]}"
rm -f "$OUT/libvosk.a"
{
    echo "CREATE $OUT/libvosk.a"
    for o in "${VOSK_OBJS[@]}"; do echo "ADDMOD $WORK/vosk-api/src/$o"; done
    for e in "${KALDI_OBJS[@]}"; do echo "ADDMOD $K/src/$e.o"; done
    for a in "$T/openfst/lib/libfst.a" "$T/openfst/lib/libfstngram.a"; do echo "ADDLIB $a"; done
    for a in libopenblas.a liblapack.a libblas.a libf2c.a; do echo "ADDLIB $T/OpenBLAS/install/lib/$a"; done
    echo SAVE
    echo END
} | ar -M
strip -g "$OUT/libvosk.a"
nm -g "$OUT/libvosk.a" 2>/dev/null | grep ' T vosk_recognizer_new' >/dev/null  # not grep -q: nm would die of SIGPIPE under pipefail
echo "built $OUT/libvosk.a"
