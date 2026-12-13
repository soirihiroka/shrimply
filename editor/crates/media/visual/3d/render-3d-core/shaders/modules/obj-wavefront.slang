#ifdef SHRIMPLY_SOFTWARE_RAYS
bool wavefront_slot(uint2 thread_xy, out uint2 pixel, out uint index)
{
    uint2 extent = software_address.data->wavefront_extent;
    pixel = thread_xy + software_address.data->wavefront_origin;
    index = thread_xy.y * extent.x + thread_xy.x;
    return thread_xy.x < extent.x && thread_xy.y < extent.y
        && pixel.x < output_size.width && pixel.y < output_size.height;
}

#define WAVEFRONT_ENTRY(name) \
    [shader("compute")] \
    [numthreads(8, 8, 1)] \
    void name(uint3 thread_id : SV_DispatchThreadID)

#define WAVEFRONT_WORK(name, call) \
    WAVEFRONT_ENTRY(name) \
    { \
        uint2 pixel; \
        uint index; \
        if (!wavefront_slot(thread_id.xy, pixel, index)) \
            return; \
        call; \
    }

#define WAVEFRONT_SAMPLE(name, call) \
    WAVEFRONT_ENTRY(name) \
    { \
        uint2 pixel; \
        uint index; \
        if (!wavefront_slot(thread_id.xy, pixel, index) \
            || software_address.data->accumulation_data[index].done != 0u) \
            return; \
        call; \
    }

WAVEFRONT_WORK(obj_transport_scatter_compute, transport_scatter(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_transport_trace_compute, transport_trace(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_transport_miss_compute, transport_miss(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_transport_unwind_compute, transport_unwind(software_address.data->transport_work_data[index], pixel))
WAVEFRONT_WORK(obj_ground_prepare_compute, transport_ground_prepare(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_ground_shadow_compute, transport_ground_shadow(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_ground_push_compute, transport_ground_push(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_surface_prepare_compute, surface_prepare(software_address.data->transport_work_data[index], pixel))
WAVEFRONT_WORK(obj_surface_direct_compute, surface_direct(software_address.data->transport_work_data[index], pixel))
WAVEFRONT_WORK(obj_surface_environment_compute, surface_environment(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_surface_reservoir_compute, surface_reservoir(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_surface_visibility_compute, surface_visibility(software_address.data->transport_work_data[index]))
WAVEFRONT_WORK(obj_surface_toon_finish_compute, surface_toon_finish(software_address.data->transport_work_data[index], pixel))
WAVEFRONT_WORK(obj_surface_finish_compute, surface_finish(software_address.data->transport_work_data[index], pixel))

[shader("compute")]
[numthreads(1, 1, 1)]
void reflect_wavefront(
    uniform TransportWork work,
    uniform SampleRayWork sample,
    uniform PixelAccumulator accumulation) {}

WAVEFRONT_ENTRY(obj_sample_init_compute)
{
    uint2 pixel;
    uint index;
    if (!wavefront_slot(thread_id.xy, pixel, index))
        return;
    PixelAccumulator value;
    value.moments.color = float4(0.0);
    value.moments.background = float4(0.0);
    value.moments.squared_error = float4(0.0);
    value.moments.count = 0u;
    value.done = 0u;
    software_address.data->accumulation_data[index] = value;
}

WAVEFRONT_ENTRY(obj_sample_begin_compute)
{
    uint2 pixel;
    uint index;
    if (!wavefront_slot(thread_id.xy, pixel, index))
        return;
    PixelAccumulator accumulation = software_address.data->accumulation_data[index];
    if (accumulation.done != 0u)
    {
        software_address.data->transport_work_data[index].phase = TRANSPORT_DONE;
        return;
    }
    uint sample_index = accumulation.moments.count;
    float2 offset = sample_offset(scene.sampling, scene.toon.anti_aliasing, sample_index, pixel);
    sample_begin(
        software_address.data->sample_work_data[index],
        software_address.data->transport_work_data[index],
        float2(pixel) + 0.5 + offset,
        pixel,
        uint2(output_size.width, output_size.height),
        random_seed(pixel, sample_index));
}

WAVEFRONT_SAMPLE(
    obj_sample_primary_finish_compute,
    sample_primary_finish(software_address.data->sample_work_data[index], software_address.data->transport_work_data[index]))
WAVEFRONT_SAMPLE(
    obj_sample_ground_begin_compute,
    sample_ground_begin(software_address.data->sample_work_data[index], software_address.data->transport_work_data[index]))
WAVEFRONT_SAMPLE(
    obj_sample_reflection_begin_compute,
    sample_reflection_begin(software_address.data->sample_work_data[index], software_address.data->transport_work_data[index]))
WAVEFRONT_SAMPLE(
    obj_sample_ground_finish_compute,
    sample_ground_finish(software_address.data->sample_work_data[index], software_address.data->transport_work_data[index], pixel))

WAVEFRONT_ENTRY(obj_sample_accumulate_compute)
{
    uint2 pixel;
    uint index;
    if (!wavefront_slot(thread_id.xy, pixel, index))
        return;
    PixelAccumulator* slot = &software_address.data->accumulation_data[index];
    if (slot->done != 0u)
        return;
    SampleRayWork sample = software_address.data->sample_work_data[index];
    if (sample.phase != SAMPLE_COMPLETE)
        return;
    slot->done = accumulate_sample(slot->moments, scene.sampling, sample.color, sample.background) ? 1u : 0u;
}

WAVEFRONT_ENTRY(obj_sample_finalize_compute)
{
    uint2 pixel;
    uint index;
    if (!wavefront_slot(thread_id.xy, pixel, index))
        return;
    SampleMoments moments = software_address.data->accumulation_data[index].moments;
    object_finish_pixel(pixel, uint2(output_size.width, output_size.height), moments.color, moments.background);
}
#endif
