# Video Segmentation

The <span class="guilabel">Segment Anything 2</span> modifier follows a subject through a video
and creates an alpha mask.

## Create a mask

1. Select a visual clip and add the <span class="guilabel">Segment Anything 2</span> modifier.
1. Move the playhead to a frame where the subject is clear.
1. Click the subject in the preview to add a foreground point. Right-click or
   Control-click to mark background that should be excluded.
1. Add more points as needed, or drag across the preview to draw a box around
   the subject.
1. Select <span class="guilabel">Analyze</span> and keep the compute server running until the
   mask is ready.

## Adjust the result

<span class="guilabel">Threshold</span> moves the mask edge. <span class="guilabel">Edge softness</span> feathers
it. <span class="guilabel">Invert</span> swaps inside and outside.

After you move a point, change the box, or pick another model, select
<span class="guilabel">Reanalyze</span>.

## Requirements and limits

* Runs on **CUDA or CPU** (CUDA is strongly recommended for longer clips).
* The server can offer SAM 2.1 tiny, small, base-plus, and large.
* Very long or high-frame-count clips are bounded by the server's 8 GiB frame
  archive limit.
