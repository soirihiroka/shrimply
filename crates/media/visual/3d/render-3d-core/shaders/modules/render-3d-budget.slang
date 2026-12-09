#include "scene-parameter.slang"
module render_3d_budget;
import render_3d_abi;
import render_3d_sampling;
public struct SampleMoments
{
    public float4 color;
    public float4 background;
    public float4 squared_error;
    public uint count;
};
public bool accumulate_sample(inout SampleMoments state, SamplingBudget budget, float4 color, float4 background)
{
    state.count += 1u;
    float4 delta = color-state.color;
    state.color += delta/float(state.count);
    state.background += (background-state.background)/float(state.count);
    state.squared_error += delta*(color-state.color);
    return state.count >= budget.maximum_samples || (budget.adaptive != 0u
        && state.count >= budget.minimum_samples
        && adaptive_converged(state.color,state.squared_error,state.count,budget.relative_error));
}
