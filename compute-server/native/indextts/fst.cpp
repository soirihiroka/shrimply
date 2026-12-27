#include <fst/compose.h>
#include <fst/shortest-path.h>
#include <fst/string.h>
#include <memory>

using namespace fst;

extern "C" StdFst* fst_open(const char* path) noexcept {
    try { return StdVectorFst::Read(path); } catch (...) { return nullptr; }
}
extern "C" void fst_close(StdFst* fst) { delete fst; }

extern "C" char* fst_apply(const StdFst* grammar, const char* text) noexcept {
    try {
        StdVectorFst input, path;
        if (!StdStringCompiler{}(text, &input)) return nullptr;
        StdComposeFst lattice(input, *grammar);
        ShortestPath(lattice, &path);
        if (path.Start() == kNoStateId) return nullptr;
        std::string output;
        for (auto state = path.Start(); path.Final(state) == TropicalWeight::Zero();) {
            ArcIterator<StdVectorFst> arcs(path, state);
            if (arcs.Done()) return nullptr;
            const auto& arc = arcs.Value();
            if (arc.olabel) output.push_back(static_cast<char>(arc.olabel));
            state = arc.nextstate;
        }
        return strdup(output.c_str());
    } catch (...) { return nullptr; }
}
extern "C" void fst_release(char* text) { free(text); }
