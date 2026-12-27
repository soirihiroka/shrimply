// The Slang compiler reflects each entry point and its parameter layout into Rust.
#define KERNEL(name, Type) [shader("compute")] [numthreads(128,1,1)] void name(uint id:SV_DispatchThreadID, uniform Type p)

#include "tensor.slang"
#include "attention.slang"
#include "audio.slang"
#include "vision.slang"
#include "sampling.slang"
#include "mediapipe.slang"
#include "sam2.slang"
#include "vggt.slang"
