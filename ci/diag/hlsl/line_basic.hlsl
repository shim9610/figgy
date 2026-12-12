struct Transform {
    float2 data_min;
    float2 data_max;
    float2 data_min_lo;
    float2 data_max_lo;
    float2 scale_log;
    float2 pixel_to_ndc;
    float2 data_to_panel_scale;
    float2 data_to_panel_offset;
    float4 style_params[3];
    float4 polar_angle;
    float4 polar_extent;
    float4 ternary_lt;
    float4 ternary_r;
    float4 breaks[6];
    float4 break_info;
    float4 scale_prob;
};

struct Style {
    float4 color_premul;
    float line_width_px;
    float point_radius_px;
    float cap_half_px;
    float cap_width_px;
    uint shape_id;
    uint dash_len;
    uint series_salt;
    uint primitive_flags;
    float4 dash[2];
};

struct AxisCuts {
    float2 count_scale;
};

struct View3d {
    row_major float4x4 view_proj;
    row_major float4x4 view_proj_live;
    float2 z_min;
    float2 z_max;
    float4 flags;
    float4 half_extents;
    float4 eye;
    float4 light;
    float4 cue;
    float4 cue_color;
};

struct ArcDivision {
    uint2 quotient;
    uint remainder;
    int _end_pad_0;
};

struct ArcCell {
    uint index;
    float fraction;
};

struct StepPiece {
    float2 x0_;
    float2 y0_;
    float2 x1_;
    float2 y1_;
    uint axis;
    int _end_pad_0;
};

struct AreaPiece {
    StepPiece top;
    StepPiece bottom;
};

struct StarVsParams {
    uint n_points;
    uint x_base;
    uint y_base;
    uint mode;
};

struct DataPickQuery {
    float4 cursor_ndc_t;
    float4 limits;
    uint4 data;
    uint4 bases;
    float4 baseline;
};

struct DataPickCandidate {
    uint valid;
    uint paint_order;
    uint kind;
    uint index0_;
    uint index1_;
    uint index2_;
    float distance_px;
    uint primitive_order;
};

struct VsIn {
    float2 x_a : LOC0;
    float2 y_a : LOC1;
    float2 x_b : LOC2;
    float2 y_b : LOC3;
};

struct VsArc {
    uint2 arc_a : LOC4;
    uint2 arc_b : LOC5;
};

struct VsOut {
    float4 pos : SV_Position;
    float dist_px : LOC0;
    float along_px : LOC1;
    float side_px : LOC2;
    float segment_len_px : LOC3;
    float2 polar_px : LOC4;
    nointerpolation float4 polar_limits : LOC5;
    nointerpolation float4 polar_sector : LOC6;
};

struct StripSlot {
    uint piece;
    uint local;
};

struct VsTernaryC {
    float2 c_a : LOC6;
    float2 c_b : LOC7;
};

struct VsZ {
    float2 z_a : LOC6;
    float2 z_b : LOC7;
};

struct VsLinePickOut {
    float4 pos : SV_Position;
    float dist_px : LOC0;
    float along_px : LOC1;
    float side_px : LOC2;
    float segment_len_px : LOC3;
    nointerpolation uint index : LOC4;
    float chord_t : LOC5;
};

struct VsValue {
    float2 value_a : LOC6;
    float2 value_b : LOC7;
};

struct MappedVsOut {
    float4 pos : SV_Position;
    float dist_px : LOC0;
    float along_px : LOC1;
    float side_px : LOC2;
    float segment_len_px : LOC3;
    float2 polar_px : LOC4;
    nointerpolation float4 polar_limits : LOC5;
    nointerpolation float4 polar_sector : LOC6;
    float2 value : LOC7;
    nointerpolation uint value_missing : LOC8;
};

struct PointValueMapParams {
    float2 z_min;
    float2 z_max;
    float2 size_domain_min;
    float2 size_domain_max;
    float2 size_px;
    uint flags;
    uint stop_count;
    float4 nan_color_premul;
};

struct VsAreaBase {
    float2 base_a : LOC4;
    float2 base_b : LOC5;
};

struct AreaOut {
    float4 pos : SV_Position;
    float2 polar_px : LOC0;
    nointerpolation float4 polar_limits : LOC1;
    nointerpolation float4 polar_sector : LOC2;
};

struct RibbonOut {
    float4 pos : SV_Position;
    float cross_d : LOC0;
    float center_i : LOC1;
    float cap_d : LOC2;
    float2 polar_px : LOC3;
    nointerpolation float4 polar_limits : LOC4;
    nointerpolation float4 polar_sector : LOC5;
};

struct StarOut {
    float4 pos : SV_Position;
    float2 uv : LOC0;
    float3 tint : LOC1;
    float brightness : LOC2;
    float2 polar_px : LOC3;
    nointerpolation float4 polar_limits : LOC4;
    nointerpolation float4 polar_sector : LOC5;
};

struct ParallelParams {
    uint rows;
    uint axes;
    uint color_lane;
    uint flags;
};

struct ParallelAxis {
    float2 lo;
    float span_inv;
    uint mode;
};

struct ParallelVsOut {
    float4 pos : SV_Position;
    float dist_px : LOC0;
    float along_px : LOC1;
    float side_px : LOC2;
    float segment_len_px : LOC3;
    float2 polar_px : LOC4;
    nointerpolation float4 polar_limits : LOC5;
    nointerpolation float4 polar_sector : LOC6;
    nointerpolation float4 color_premul : LOC7;
};

struct ParallelEnd {
    float f;
    bool valid;
};

static const float ARC_UNITS_PER_PX = 65536.0;
static const float LINE_AA_EXTENT_PX = 0.5;
static const uint SKETCH_SUBDIV = 8u;
static const uint LINE_STEP_SHIFT = 2u;
static const uint LINE_STEP_MASK = 3u;
static const uint LINE_STEP_LINEAR = 0u;
static const uint LINE_STEP_PRE = 1u;
static const uint LINE_STEP_POST = 2u;
static const uint LINE_STEP_MID = 3u;
static const uint LINE_ARC_SHIFT = 4u;
static const uint STEP_AXIS_NONE = 0u;
static const uint STEP_AXIS_X = 1u;
static const uint STEP_AXIS_Y = 2u;
static const uint STEP_AXIS_POINT = 3u;
static const uint AREA_FILL_TO_SERIES = 16u;
static const uint VALUE_MAP_COLOR = 1u;
static const uint VALUE_MAP_LOG_Z = 4u;
static const float CONS_CLUMP_WAVELENGTH_PX = 90.0;
static const uint CONS_RIBBON_SUBDIV = 8u;
static const uint PARALLEL_COLOR = 1u;
static const uint PARALLEL_AXIS_INVERTED = 1u;
static const uint PARALLEL_AXIS_LOG = 2u;
static const uint PARALLEL_PICK_WORKGROUP_SIZE = 64u;
static const bool FIGGY_EXPLICIT_WORKGROUP_ZERO = false;

cbuffer transform : register(b0) { Transform transform; }
cbuffer style : register(b0, space1) { Style style; }
cbuffer view3d : register(b4, space3) { View3d view3d; }
ByteAddressBuffer star_arc : register(t0, space3);
ByteAddressBuffer star_pool : register(t1, space3);
cbuffer star_vsp : register(b2, space3) { StarVsParams star_vsp; }
cbuffer line_value_map : register(b0, space3) { PointValueMapParams line_value_map; }
ByteAddressBuffer line_value_stops : register(t1, space3);
Texture2D<float4> cons_psf_tex : register(t0, space2);
Texture2D<float4> cons_lut_tex : register(t1, space2);
SamplerState nagaSamplerHeap[2048]: register(s0, space0);
SamplerComparisonState nagaComparisonSamplerHeap[2048]: register(s0, space1);
StructuredBuffer<uint> nagaGroup2SamplerIndexArray : register(t2, space255);
static const SamplerState cons_samp = nagaSamplerHeap[nagaGroup2SamplerIndexArray[2]];
ByteAddressBuffer parallel_pool : register(t2, space3);
cbuffer parallel_params : register(b3, space3) { ParallelParams parallel_params; }
ByteAddressBuffer parallel_lanes : register(t4, space3);
ByteAddressBuffer parallel_axes : register(t5, space3);
cbuffer data_pick_query : register(b1, space1) { DataPickQuery data_pick_query; }
RWByteAddressBuffer data_pick_partials : register(u3, space1);
RWByteAddressBuffer data_pick_output : register(u8, space1);
groupshared DataPickCandidate parallel_pick_shared[64];

struct VertexOutput_vs_main {
    float dist_px_1 : LOC0;
    float along_px : LOC1;
    float side_px : LOC2;
    float segment_len_px : LOC3;
    float2 polar_px : LOC4;
    nointerpolation float4 polar_limits : LOC5;
    nointerpolation float4 polar_sector : LOC6;
    float4 pos : SV_Position;
};

struct VertexOutput_vs_ternary {
    float dist_px_2 : LOC0;
    float along_px_1 : LOC1;
    float side_px_1 : LOC2;
    float segment_len_px_1 : LOC3;
    float2 polar_px_1 : LOC4;
    nointerpolation float4 polar_limits_1 : LOC5;
    nointerpolation float4 polar_sector_1 : LOC6;
    float4 pos_1 : SV_Position;
};

struct VertexOutput_vs_3d {
    float dist_px_3 : LOC0;
    float along_px_2 : LOC1;
    float side_px_2 : LOC2;
    float segment_len_px_2 : LOC3;
    float2 polar_px_2 : LOC4;
    nointerpolation float4 polar_limits_2 : LOC5;
    nointerpolation float4 polar_sector_2 : LOC6;
    float4 pos_2 : SV_Position;
};

struct VertexOutput_vs_3d_pick {
    float dist_px_4 : LOC0;
    float along_px_3 : LOC1;
    float side_px_3 : LOC2;
    float segment_len_px_3 : LOC3;
    nointerpolation uint index_1 : LOC4;
    float chord_t : LOC5;
    float4 pos_3 : SV_Position;
};

struct FragmentInput_fs_3d_pick {
    float dist_px_5 : LOC0;
    float along_px_4 : LOC1;
    float side_px_4 : LOC2;
    float segment_len_px_4 : LOC3;
    nointerpolation uint index_2 : LOC4;
    float chord_t_1 : LOC5;
    float4 pos_4 : SV_Position;
};

struct FragmentInput_fs_main {
    float dist_px_6 : LOC0;
    float along_px_5 : LOC1;
    float side_px_5 : LOC2;
    float segment_len_px_5 : LOC3;
    float2 polar_px_3 : LOC4;
    nointerpolation float4 polar_limits_3 : LOC5;
    nointerpolation float4 polar_sector_3 : LOC6;
    float4 pos_5 : SV_Position;
};

struct FragmentInput_fs_3d {
    float dist_px_7 : LOC0;
    float along_px_6 : LOC1;
    float side_px_6 : LOC2;
    float segment_len_px_6 : LOC3;
    float2 polar_px_4 : LOC4;
    nointerpolation float4 polar_limits_4 : LOC5;
    nointerpolation float4 polar_sector_4 : LOC6;
    float4 pos_6 : SV_Position;
};

struct VertexOutput_vs_main_mapped {
    float dist_px_8 : LOC0;
    float along_px_7 : LOC1;
    float side_px_7 : LOC2;
    float segment_len_px_7 : LOC3;
    float2 polar_px_5 : LOC4;
    nointerpolation float4 polar_limits_5 : LOC5;
    nointerpolation float4 polar_sector_5 : LOC6;
    float2 value_1 : LOC7;
    nointerpolation uint value_missing : LOC8;
    float4 pos_7 : SV_Position;
};

struct FragmentInput_fs_main_mapped {
    float dist_px_9 : LOC0;
    float along_px_8 : LOC1;
    float side_px_8 : LOC2;
    float segment_len_px_8 : LOC3;
    float2 polar_px_6 : LOC4;
    nointerpolation float4 polar_limits_6 : LOC5;
    nointerpolation float4 polar_sector_6 : LOC6;
    float2 value_2 : LOC7;
    nointerpolation uint value_missing_1 : LOC8;
    float4 pos_8 : SV_Position;
};

struct FragmentInput_fs_constellation_line {
    float dist_px_10 : LOC0;
    float along_px_9 : LOC1;
    float side_px_9 : LOC2;
    float segment_len_px_9 : LOC3;
    float2 polar_px_7 : LOC4;
    nointerpolation float4 polar_limits_7 : LOC5;
    nointerpolation float4 polar_sector_7 : LOC6;
    float4 pos_9 : SV_Position;
};

struct VertexOutput_vs_area {
    float2 polar_px_8 : LOC0;
    nointerpolation float4 polar_limits_8 : LOC1;
    nointerpolation float4 polar_sector_8 : LOC2;
    float4 pos_10 : SV_Position;
};

struct FragmentInput_fs_area {
    float2 polar_px_9 : LOC0;
    nointerpolation float4 polar_limits_9 : LOC1;
    nointerpolation float4 polar_sector_9 : LOC2;
    float4 pos_11 : SV_Position;
};

struct VertexOutput_vs_sketch {
    float dist_px_11 : LOC0;
    float along_px_10 : LOC1;
    float side_px_10 : LOC2;
    float segment_len_px_10 : LOC3;
    float2 polar_px_10 : LOC4;
    nointerpolation float4 polar_limits_10 : LOC5;
    nointerpolation float4 polar_sector_10 : LOC6;
    float4 pos_12 : SV_Position;
};

struct VertexOutput_vs_ribbon {
    float cross_d : LOC0;
    float center_i : LOC1;
    float cap_d : LOC2;
    float2 polar_px_11 : LOC3;
    nointerpolation float4 polar_limits_11 : LOC4;
    nointerpolation float4 polar_sector_11 : LOC5;
    float4 pos_13 : SV_Position;
};

struct FragmentInput_fs_ribbon {
    float cross_d_1 : LOC0;
    float center_i_1 : LOC1;
    float cap_d_1 : LOC2;
    float2 polar_px_12 : LOC3;
    nointerpolation float4 polar_limits_12 : LOC4;
    nointerpolation float4 polar_sector_12 : LOC5;
    float4 pos_14 : SV_Position;
};

struct VertexOutput_vs_stars {
    float2 uv : LOC0;
    float3 tint : LOC1;
    float brightness : LOC2;
    float2 polar_px_13 : LOC3;
    nointerpolation float4 polar_limits_13 : LOC4;
    nointerpolation float4 polar_sector_13 : LOC5;
    float4 pos_15 : SV_Position;
};

struct FragmentInput_fs_stars {
    float2 uv_1 : LOC0;
    float3 tint_1 : LOC1;
    float brightness_1 : LOC2;
    float2 polar_px_14 : LOC3;
    nointerpolation float4 polar_limits_14 : LOC4;
    nointerpolation float4 polar_sector_14 : LOC5;
    float4 pos_16 : SV_Position;
};

struct VertexOutput_vs_parallel {
    float dist_px_12 : LOC0;
    float along_px_11 : LOC1;
    float side_px_11 : LOC2;
    float segment_len_px_11 : LOC3;
    float2 polar_px_15 : LOC4;
    nointerpolation float4 polar_limits_15 : LOC5;
    nointerpolation float4 polar_sector_15 : LOC6;
    nointerpolation float4 color_premul : LOC7;
    float4 pos_17 : SV_Position;
};

struct VertexOutput_vs_parallel_selected {
    float dist_px_13 : LOC0;
    float along_px_12 : LOC1;
    float side_px_12 : LOC2;
    float segment_len_px_12 : LOC3;
    float2 polar_px_16 : LOC4;
    nointerpolation float4 polar_limits_16 : LOC5;
    nointerpolation float4 polar_sector_16 : LOC6;
    nointerpolation float4 color_premul_1 : LOC7;
    float4 pos_18 : SV_Position;
};

struct FragmentInput_fs_parallel {
    float dist_px_14 : LOC0;
    float along_px_13 : LOC1;
    float side_px_13 : LOC2;
    float segment_len_px_13 : LOC3;
    float2 polar_px_17 : LOC4;
    nointerpolation float4 polar_limits_17 : LOC5;
    nointerpolation float4 polar_sector_17 : LOC6;
    nointerpolation float4 color_premul_2 : LOC7;
    float4 pos_19 : SV_Position;
};

AxisCuts ConstructAxisCuts(float2 arg0) {
    AxisCuts ret = (AxisCuts)0;
    ret.count_scale = arg0;
    return ret;
}

AxisCuts no_cuts()
{
    const AxisCuts axiscuts = ConstructAxisCuts(float2(0.0, 1.0));
    return axiscuts;
}

AxisCuts cuts_of(float4 breaks[6], float4 info, uint axis)
{
    const AxisCuts _e3 = no_cuts();
    const AxisCuts axiscuts_1 = _e3;
    return axiscuts_1;
}

bool prob_in_domain(float2 pair)
{
    return false;
}

float maybe_log(float v, float is_log)
{
    float lv = (log(max(v, 1e-30)) / 2.3025851);
    if ((is_log > 0.5)) {
        return lv;
    }
    return lerp(v, lv, is_log);
}

float axis_data_t(float2 v_1, float min_hi, float max_hi, float min_lo, float max_lo, float is_log_1, float prob)
{
    float range = mad(1.0, (max_hi - min_hi), (max_lo - min_lo));
    float raw = (v_1.x + v_1.y);
    float linear_num = mad(1.0, (v_1.x - min_hi), (v_1.y - min_lo));
    const float _e20 = maybe_log(raw, is_log_1);
    float log_num = ((_e20 - min_hi) - min_lo);
    if ((is_log_1 > 0.5)) {
        return (log_num / range);
    }
    return lerp((linear_num / range), (log_num / range), is_log_1);
}

float axis_pair_to_t(float2 v_2, float min_hi_1, float max_hi_1, float min_lo_1, float max_lo_1, float is_log_2, float prob_1, float panel_scale, float panel_offset, AxisCuts cuts)
{
    const float _e10 = axis_data_t(v_2, min_hi_1, max_hi_1, min_lo_1, max_lo_1, is_log_2, prob_1);
    return mad(_e10, panel_scale, panel_offset);
}

float2 polar_ndc(Transform t, float ty, float2 xv)
{
    return ((abs(ty) + 2.0)).xx;
}

bool polar_sample_valid(Transform t_1, float2 xv_1, float2 yv)
{
    return (t_1.polar_angle.x < 0.5);
}

bool polar_fragment_visible(float2 px, float4 limits, float4 sector)
{
    return (limits.x < 0.5);
}

float2 data_to_ndc(Transform t_2, float2 xv_2, float2 yv_1)
{
    const AxisCuts _e22 = cuts_of(t_2.breaks, t_2.break_info, 0u);
    const float _e23 = axis_pair_to_t(xv_2, t_2.data_min.x, t_2.data_max.x, t_2.data_min_lo.x, t_2.data_max_lo.x, t_2.scale_log.x, t_2.scale_prob.x, t_2.data_to_panel_scale.x, t_2.data_to_panel_offset.x, _e22);
    const AxisCuts _e43 = cuts_of(t_2.breaks, t_2.break_info, 1u);
    const float _e44 = axis_pair_to_t(yv_1, t_2.data_min.y, t_2.data_max.y, t_2.data_min_lo.y, t_2.data_max_lo.y, t_2.scale_log.y, t_2.scale_prob.y, t_2.data_to_panel_scale.y, t_2.data_to_panel_offset.y, _e43);
    if ((t_2.polar_angle.x > 0.5)) {
        const float2 _e49 = polar_ndc(t_2, _e44, xv_2);
        return _e49;
    }
    return ((float2(_e23, _e44) * 2.0) - (1.0).xx);
}

float2 ternary_ndc(Transform t_3, float2 xv_3, float2 yv_2, float2 cv)
{
    float x = (xv_3.x + xv_3.y);
    float y = (yv_2.x + yv_2.y);
    float c_2 = (cv.x + cv.y);
    return ((((t_3.ternary_lt.xy * x) + (t_3.ternary_lt.zw * y)) + (t_3.ternary_r.xy * c_2)) / (((x + y) + c_2)).xx);
}

float axis_baseline_ndc(Transform t_4, float2 base_1, uint axis_1)
{
    bool local_10 = (bool)0;
    bool local_11 = (bool)0;

    float value_3 = (base_1.x + base_1.y);
    float2 one = float2(1.0, 0.0);
    if ((t_4.scale_prob[min(uint(axis_1), 3u)] > 0.5)) {
        const bool _e15 = prob_in_domain(base_1);
        local_10 = !(_e15);
    } else {
        local_10 = false;
    }
    bool _e18 = local_10;
    if (_e18) {
        float range_1 = ((t_4.data_max[min(uint(axis_1), 1u)] - t_4.data_min[min(uint(axis_1), 1u)]) + (t_4.data_max_lo[min(uint(axis_1), 1u)] - t_4.data_min_lo[min(uint(axis_1), 1u)]));
        bool low = (value_3 < 0.5);
        float data_t = ((low == (range_1 > 0.0)) ? 0.0 : 1.0);
        return ((mad(data_t, t_4.data_to_panel_scale[min(uint(axis_1), 1u)], t_4.data_to_panel_offset[min(uint(axis_1), 1u)]) * 2.0) - 1.0);
    }
    if ((t_4.scale_log[min(uint(axis_1), 1u)] != 0.0)) {
        local_11 = !((value_3 > 0.0));
    } else {
        local_11 = false;
    }
    bool _e57 = local_11;
    if (_e57) {
        return ((t_4.data_to_panel_offset[min(uint(axis_1), 1u)] * 2.0) - 1.0);
    }
    bool on_y = (axis_1 != 0u);
    const float2 _e68 = data_to_ndc(t_4, (on_y ? one : base_1), (on_y ? base_1 : one));
    return _e68[min(uint(axis_1), 1u)];
}

float2 data_to_px(Transform t_5, float2 xv_4, float2 yv_3)
{
    const float2 _e3 = data_to_ndc(t_5, xv_4, yv_3);
    return (_e3 / t_5.pixel_to_ndc);
}

bool sample_finite(float v_3)
{
    return ((asuint(v_3) & 2139095040u) != 2139095040u);
}

bool ternary_sample_valid(float2 xv_5, float2 yv_4, float2 cv_1)
{
    bool local_12 = (bool)0;
    bool local_13 = (bool)0;
    bool local_14 = (bool)0;
    bool local_15 = (bool)0;
    bool local_16 = (bool)0;
    bool local_17 = (bool)0;
    bool local_18 = (bool)0;
    bool local_19 = (bool)0;
    bool local_20 = (bool)0;
    bool local_21 = (bool)0;
    bool local_22 = (bool)0;
    bool local_23 = (bool)0;

    float x_1 = (xv_5.x + xv_5.y);
    float y_1 = (yv_4.x + yv_4.y);
    float c_3 = (cv_1.x + cv_1.y);
    const bool _e13 = sample_finite(xv_5.x);
    if (_e13) {
        const bool _e17 = sample_finite(xv_5.y);
        local_12 = _e17;
    } else {
        local_12 = false;
    }
    bool _e19 = local_12;
    if (_e19) {
        const bool _e23 = sample_finite(yv_4.x);
        local_13 = _e23;
    } else {
        local_13 = false;
    }
    bool _e25 = local_13;
    if (_e25) {
        const bool _e29 = sample_finite(yv_4.y);
        local_14 = _e29;
    } else {
        local_14 = false;
    }
    bool _e31 = local_14;
    if (_e31) {
        const bool _e35 = sample_finite(cv_1.x);
        local_15 = _e35;
    } else {
        local_15 = false;
    }
    bool _e37 = local_15;
    if (_e37) {
        const bool _e41 = sample_finite(cv_1.y);
        local_16 = _e41;
    } else {
        local_16 = false;
    }
    bool _e43 = local_16;
    if (_e43) {
        const bool _e46 = sample_finite(x_1);
        local_17 = _e46;
    } else {
        local_17 = false;
    }
    bool _e48 = local_17;
    if (_e48) {
        const bool _e51 = sample_finite(y_1);
        local_18 = _e51;
    } else {
        local_18 = false;
    }
    bool _e53 = local_18;
    if (_e53) {
        const bool _e56 = sample_finite(c_3);
        local_19 = _e56;
    } else {
        local_19 = false;
    }
    bool _e58 = local_19;
    if (_e58) {
        local_20 = (x_1 >= 0.0);
    } else {
        local_20 = false;
    }
    bool _e64 = local_20;
    if (_e64) {
        local_21 = (y_1 >= 0.0);
    } else {
        local_21 = false;
    }
    bool _e70 = local_21;
    if (_e70) {
        local_22 = (c_3 >= 0.0);
    } else {
        local_22 = false;
    }
    bool _e76 = local_22;
    if (_e76) {
        local_23 = (((x_1 + y_1) + c_3) > 0.0);
    } else {
        local_23 = false;
    }
    bool _e84 = local_23;
    return _e84;
}

bool sample_valid(Transform t_6, float2 xv_6, float2 yv_5)
{
    bool ok = (bool)0;

    float x_2 = (xv_6.x + xv_6.y);
    float y_2 = (yv_5.x + yv_5.y);
    const bool _e10 = sample_finite(xv_6.x);
    const bool _e12 = sample_finite(xv_6.y);
    ok = (_e10 & _e12);
    bool _e15 = ok;
    const bool _e17 = sample_finite(yv_5.x);
    const bool _e20 = sample_finite(yv_5.y);
    ok = ((_e15 & _e17) & _e20);
    bool _e22 = ok;
    const bool _e23 = sample_finite(x_2);
    const bool _e25 = sample_finite(y_2);
    ok = ((_e22 & _e23) & _e25);
    bool _e27 = ok;
    ok = (_e27 & ((t_6.scale_log.x == 0.0) | (x_2 > 0.0)));
    bool _e36 = ok;
    ok = (_e36 & ((t_6.scale_log.y == 0.0) | (y_2 > 0.0)));
    bool _e45 = ok;
    const bool _e50 = prob_in_domain(xv_6);
    ok = (_e45 & ((t_6.scale_prob.x < 0.5) | _e50));
    bool _e53 = ok;
    const bool _e58 = prob_in_domain(yv_5);
    ok = (_e53 & ((t_6.scale_prob.y < 0.5) | _e58));
    bool _e61 = ok;
    const bool _e62 = polar_sample_valid(t_6, xv_6, yv_5);
    return (_e61 & _e62);
}

float2 polar_clip_offset(Transform t_7, float2 ndc)
{
    float2 center_1 = (((t_7.data_to_panel_offset + (t_7.data_to_panel_scale * 0.5)) * 2.0) - (1.0).xx);
    return ((ndc - center_1) / t_7.pixel_to_ndc);
}

float4 polar_clip_limits(Transform t_8)
{
    float4 p_6 = t_8.polar_angle;
    float4 e = t_8.polar_extent;
    return float4(p_6.x, e.w, (e.w * p_6.w), ((e.y > e.x) ? 1.0 : 0.0));
}

float4 polar_clip_sector(Transform t_9)
{
    float4 p_7 = t_9.polar_angle;
    float4 e_1 = t_9.polar_extent;
    return float4(p_7.y, p_7.z, e_1.x, e_1.y);
}

float view3d_axis_t(float2 pair_1, uint axis_2)
{
    if ((axis_2 == 0u)) {
        float _e7 = transform.data_min.x;
        float _e11 = transform.data_max.x;
        float _e15 = transform.data_min_lo.x;
        float _e19 = transform.data_max_lo.x;
        float _e23 = transform.scale_log.x;
        const AxisCuts _e27 = no_cuts();
        const float _e28 = axis_pair_to_t(pair_1, _e7, _e11, _e15, _e19, _e23, 0.0, 1.0, 0.0, _e27);
        return _e28;
    }
    float _e32 = transform.data_min.y;
    float _e36 = transform.data_max.y;
    float _e40 = transform.data_min_lo.y;
    float _e44 = transform.data_max_lo.y;
    float _e48 = transform.scale_log.y;
    const AxisCuts _e52 = no_cuts();
    const float _e53 = axis_pair_to_t(pair_1, _e32, _e36, _e40, _e44, _e48, 0.0, 1.0, 0.0, _e52);
    return _e53;
}

float view3d_z_t(float2 pair_2)
{
    float _e4 = view3d.z_min.x;
    float _e8 = view3d.z_max.x;
    float _e12 = view3d.z_min.y;
    float _e16 = view3d.z_max.y;
    float _e20 = view3d.flags.x;
    const AxisCuts _e24 = no_cuts();
    const float _e25 = axis_pair_to_t(pair_2, _e4, _e8, _e12, _e16, _e20, 0.0, 1.0, 0.0, _e24);
    return _e25;
}

float4 project_box(float3 t_10)
{
    float4x4 _e3 = view3d.view_proj;
    return mul(float4(t_10, 1.0), _e3);
}

float4 project_box_front(float3 t_11, float radius_px)
{
    float4 _e4 = view3d.eye;
    float _e9 = view3d.flags.z;
    float4 _e14 = view3d.half_extents;
    float3 shift = ((_e4.xyz * (radius_px / _e9)) / (2.0 * _e14.xyz));
    const float4 _e20 = project_box((t_11 + shift));
    return _e20;
}

float4 clip_at_depth(float4 clip_, float4 front)
{
    return float4(clip_.xy, ((front.z / front.w) * clip_.w), clip_.w);
}

bool box_visible(float3 t_12)
{
    bool local_24 = (bool)0;

    if (all((t_12 >= (-0.0001).xxx))) {
        local_24 = all((t_12 <= (1.0001).xxx));
    } else {
        local_24 = false;
    }
    bool _e14 = local_24;
    return _e14;
}

float3 view3d_point_t(float2 xv_7, float2 yv_6, float2 zv)
{
    const float _e4 = view3d_axis_t(xv_7, 0u);
    const float _e6 = view3d_axis_t(yv_6, 1u);
    const float _e7 = view3d_z_t(zv);
    return float3(_e4, _e6, _e7);
}

bool view3d_point_valid(Transform t_13, float2 xv_8, float2 yv_7, float2 zv_1)
{
    bool local_25 = (bool)0;
    bool local_26 = (bool)0;
    bool local_27 = (bool)0;
    bool local_28 = (bool)0;
    bool local_29 = (bool)0;
    bool local_30 = (bool)0;

    float z_5 = (zv_1.x + zv_1.y);
    const bool _e7 = sample_valid(t_13, xv_8, yv_7);
    if (_e7) {
        const bool _e11 = sample_finite(zv_1.x);
        local_25 = _e11;
    } else {
        local_25 = false;
    }
    bool _e13 = local_25;
    if (_e13) {
        const bool _e17 = sample_finite(zv_1.y);
        local_26 = _e17;
    } else {
        local_26 = false;
    }
    bool _e19 = local_26;
    if (_e19) {
        const bool _e22 = sample_finite(z_5);
        local_27 = _e22;
    } else {
        local_27 = false;
    }
    bool _e24 = local_27;
    if (_e24) {
        float _e30 = view3d.flags.x;
        if (!((_e30 == 0.0))) {
            local_29 = (z_5 > 0.0);
        } else {
            local_29 = true;
        }
        bool _e39 = local_29;
        local_28 = _e39;
    } else {
        local_28 = false;
    }
    bool _e41 = local_28;
    if (_e41) {
        const float3 _e44 = view3d_point_t(xv_8, yv_7, zv_1);
        const bool _e45 = box_visible(_e44);
        local_30 = _e45;
    } else {
        local_30 = false;
    }
    bool _e47 = local_30;
    return _e47;
}

uint naga_f2u32(float value) {
    return uint(clamp(value, 0.0, 4294967000.0));
}

uint view3d_pick_id()
{
    float _e3 = view3d.flags.w;
    return naga_f2u32(_e3);
}

float view_depth(float z_2, float inv_k)
{
    if ((inv_k == 0.0)) {
        return z_2;
    }
    return (1.0 / max((1.0 - (z_2 * inv_k)), 1e-6));
}

float4 depth_cue(float4 color, float z_3)
{
    float4 cue = view3d.cue;
    if ((cue.w <= 0.0)) {
        return color;
    }
    float _e11 = view3d.cue_color.w;
    const float _e12 = view_depth(z_3, _e11);
    float t_24 = clamp(((_e12 - cue.x) / max((cue.y - cue.x), 1e-6)), 0.0, 1.0);
    float f_2 = (cue.w * smoothstep(cue.z, 1.0, t_24));
    float4 _e32 = view3d.cue_color;
    return float4(lerp(color.xyz, (_e32.xyz * color.w), f_2), color.w);
}

bool ramp_finite(float v_4)
{
    return ((asuint(v_4) & 2139095040u) != 2139095040u);
}

float ramp_t(float2 zv_2, float2 z_min, float2 z_max, bool log_z)
{
    bool local_31 = (bool)0;
    bool local_32 = (bool)0;
    bool local_33 = (bool)0;
    bool local_34 = (bool)0;
    bool local_35 = (bool)0;
    float numerator = (float)0;
    bool local_36 = (bool)0;

    const bool _e5 = ramp_finite(zv_2.x);
    if (!(!(_e5))) {
        const bool _e11 = ramp_finite(zv_2.y);
        local_31 = !(_e11);
    } else {
        local_31 = true;
    }
    bool _e14 = local_31;
    if (_e14) {
        return -1.0;
    }
    float raw_1 = (zv_2.x + zv_2.y);
    const bool _e19 = ramp_finite(raw_1);
    if (!(_e19)) {
        return -1.0;
    }
    if (log_z) {
        local_32 = (raw_1 <= 0.0);
    } else {
        local_32 = false;
    }
    bool _e27 = local_32;
    if (_e27) {
        return -1.0;
    }
    float is_log_3 = (log_z ? 1.0 : 0.0);
    float linear_num_1 = ((zv_2.x - z_min.x) + (zv_2.y - z_min.y));
    const float _e40 = maybe_log(raw_1, 1.0);
    float log_num_1 = ((_e40 - z_min.x) - z_min.y);
    float span = ((z_max.x - z_min.x) + (z_max.y - z_min.y));
    const bool _e52 = ramp_finite(linear_num_1);
    if (!(!(_e52))) {
        const bool _e57 = ramp_finite(log_num_1);
        local_33 = !(_e57);
    } else {
        local_33 = true;
    }
    bool _e60 = local_33;
    if (!(_e60)) {
        const bool _e64 = ramp_finite(span);
        local_34 = !(_e64);
    } else {
        local_34 = true;
    }
    bool _e67 = local_34;
    if (!(_e67)) {
        local_35 = (span <= 0.0);
    } else {
        local_35 = true;
    }
    bool _e74 = local_35;
    if (_e74) {
        return -1.0;
    }
    numerator = lerp(linear_num_1, log_num_1, is_log_3);
    if ((is_log_3 > 0.5)) {
        numerator = log_num_1;
    }
    float _e80 = numerator;
    float normalized = (_e80 / span);
    float _e82 = numerator;
    const bool _e83 = ramp_finite(_e82);
    if (!(!(_e83))) {
        const bool _e88 = ramp_finite(normalized);
        local_36 = !(_e88);
    } else {
        local_36 = true;
    }
    bool _e91 = local_36;
    if (_e91) {
        return -1.0;
    }
    return clamp(normalized, 0.0, 1.0);
}

float2 ramp_segment(float t_14, uint n)
{
    const bool _e5 = ramp_finite(t_14);
    float tc = (!(_e5) ? 0.0 : clamp(t_14, 0.0, 1.0));
    float scaled = (tc * float((n - 1u)));
    uint index_3 = min(naga_f2u32(floor(scaled)), (n - 2u));
    return float2(float(index_3), (scaled - float(index_3)));
}

float4 ramp_blend(float4 a, float4 b_1, float frac_)
{
    if ((frac_ <= 0.0)) {
        return a;
    }
    if ((frac_ >= 1.0)) {
        return b_1;
    }
    return (a + ((b_1 - a) * frac_));
}

float sketch_hash01_(uint i, uint seed)
{
    uint h = (uint)0;

    h = ((i * 2654435769u) ^ (seed * 2246822507u));
    uint _e8 = h;
    uint _e9 = h;
    h = ((_e8 ^ (_e9 >> 16u)) * 73244475u);
    uint _e15 = h;
    uint _e16 = h;
    h = (_e15 ^ (_e16 >> 16u));
    uint _e20 = h;
    return (float(_e20) / 4294967300.0);
}

float sketch_noise_lattice(uint i_1, float f, uint seed_1)
{
    float u = ((f * f) * (3.0 - (2.0 * f)));
    const float _e9 = sketch_hash01_(i_1, seed_1);
    const float _e12 = sketch_hash01_((i_1 + 1u), seed_1);
    return ((lerp(_e9, _e12, u) * 2.0) - 1.0);
}

uint2 arc_from_px(float px_1)
{
    if (!((px_1 > 0.0))) {
        return uint2(0u, 0u);
    }
    float units = round((px_1 * ARC_UNITS_PER_PX));
    if (!((units < 1.8446744e19))) {
        return uint2(4294967295u, 4294967295u);
    }
    float high = floor((units / 4294967300.0));
    return uint2(naga_f2u32((units - (high * 4294967300.0))), naga_f2u32(high));
}

uint2 arc_add(uint2 a_1, uint2 b_2)
{
    uint low_1 = (a_1.x + b_2.x);
    return uint2(low_1, ((a_1.y + b_2.y) + ((low_1 < a_1.x) ? 1u : 0u)));
}

uint2 arc_sub(uint2 a_2, uint2 b_3)
{
    return uint2((a_2.x - b_3.x), ((a_2.y - b_3.y) - ((a_2.x < b_3.x) ? 1u : 0u)));
}

bool arc_less(uint2 a_3, uint2 b_4)
{
    bool local_37 = (bool)0;
    bool local_38 = (bool)0;

    if (!((a_3.y < b_4.y))) {
        if ((a_3.y == b_4.y)) {
            local_38 = (a_3.x < b_4.x);
        } else {
            local_38 = false;
        }
        bool _e17 = local_38;
        local_37 = _e17;
    } else {
        local_37 = true;
    }
    bool _e19 = local_37;
    return _e19;
}

float arc_to_px(uint2 a_4)
{
    return ((float(a_4.y) * 65536.0) + (float(a_4.x) / ARC_UNITS_PER_PX));
}

float arc_delta(uint2 a_5, uint2 b_5)
{
    const bool _e2 = arc_less(a_5, b_5);
    if (_e2) {
        const uint2 _e3 = arc_sub(b_5, a_5);
        const float _e4 = arc_to_px(_e3);
        return -(_e4);
    }
    const uint2 _e6 = arc_sub(a_5, b_5);
    const float _e7 = arc_to_px(_e6);
    return _e7;
}

uint arc_divisor(float px_2)
{
    return naga_f2u32(clamp(round((px_2 * ARC_UNITS_PER_PX)), 1.0, 2147483500.0));
}

uint2 arc_mul_wide(uint a_6, uint b_6)
{
    uint al = (a_6 & 65535u);
    uint ah = (a_6 >> 16u);
    uint bl = (b_6 & 65535u);
    uint bh = (b_6 >> 16u);
    uint ll = (al * bl);
    uint lh = (al * bh);
    uint hl = (ah * bl);
    uint mid = (lh + hl);
    uint mid_carry = ((mid < lh) ? 65536u : 0u);
    uint low_2 = (ll + (mid << 16u));
    uint low_carry = ((low_2 < ll) ? 1u : 0u);
    return uint2(low_2, ((((ah * bh) + (mid >> 16u)) + mid_carry) + low_carry));
}

ArcDivision arc_divide(uint2 a_7, uint divisor)
{
    ArcDivision out_6 = (ArcDivision)0;
    uint rest = 0u;
    uint bit = 64u;

    out_6.quotient = uint2(0u, 0u);
    uint2 loop_bound = uint2(4294967295u, 4294967295u);
    bool loop_init = true;
    while(true) {
        if (all(loop_bound == uint2(0u, 0u))) { break; }
        loop_bound -= uint2(loop_bound.y == 0u, 1u);
        if (!loop_init) {
            uint _e55 = bit;
            bit = (_e55 - 1u);
        }
        loop_init = false;
        uint _e11 = bit;
        if ((_e11 > 0u)) {
        } else {
            break;
        }
        {
            uint _e14 = bit;
            uint i_6 = (_e14 - 1u);
            uint word = ((i_6 >= 32u) ? a_7.y : a_7.x);
            uint _e22 = rest;
            rest = ((_e22 << 1u) | ((word >> (i_6 & 31u)) & 1u));
            uint _e31 = rest;
            if ((_e31 >= divisor)) {
                uint _e33 = rest;
                rest = (_e33 - divisor);
                if ((i_6 >= 32u)) {
                    uint _e41 = out_6.quotient.y;
                    out_6.quotient.y = (_e41 | (1u << (i_6 - 32u)));
                } else {
                    uint _e51 = out_6.quotient.x;
                    out_6.quotient.x = (_e51 | (1u << i_6));
                }
            }
        }
    }
    uint _e59 = rest;
    out_6.remainder = _e59;
    ArcDivision _e60 = out_6;
    const ArcDivision arcdivision = _e60;
    return arcdivision;
}

ArcCell arc_cell(uint2 a_8, float step_px)
{
    ArcCell cell = (ArcCell)0;

    const uint _e2 = arc_divisor(step_px);
    const ArcDivision _e3 = arc_divide(a_8, _e2);
    cell.index = _e3.quotient.x;
    cell.fraction = min((float(_e3.remainder) / float(_e2)), 0.99999994);
    ArcCell _e15 = cell;
    const ArcCell arccell = _e15;
    return arccell;
}

uint2 arc_slot_position(uint slot_1, float offset, float pitch_px)
{
    const uint _e3 = arc_divisor(pitch_px);
    const uint2 _e4 = arc_mul_wide(slot_1, _e3);
    const uint2 _e9 = arc_from_px(((offset * float(_e3)) / ARC_UNITS_PER_PX));
    const uint2 _e10 = arc_add(_e4, _e9);
    return _e10;
}

float line_stroke_distance(float along, float side, float len, float half_w)
{
    float2 p_8 = float2((along - (len * 0.5)), side);
    float2 half_rect = float2(((len * 0.5) + half_w), half_w);
    float2 q_1 = (abs(p_8) - half_rect);
    float2 outside = max(q_1, float2(0.0, 0.0));
    return (length(outside) + min(max(q_1.x, q_1.y), 0.0));
}

uint naga_div(uint lhs, uint rhs) {
    return lhs / (rhs == 0u ? 1u : rhs);
}

uint naga_mod(uint lhs, uint rhs) {
    return lhs % (rhs == 0u ? 1u : rhs);
}

float dash_period(float4 dash[2], uint count)
{
    float4 spans[2] = (float4[2])0;
    float period = 0.0;
    uint i_2 = 0u;

    spans = dash;
    uint n_2 = min(count, 8u);
    uint2 loop_bound_1 = uint2(4294967295u, 4294967295u);
    bool loop_init_1 = true;
    while(true) {
        if (all(loop_bound_1 == uint2(0u, 0u))) { break; }
        loop_bound_1 -= uint2(loop_bound_1.y == 0u, 1u);
        if (!loop_init_1) {
            uint _e24 = i_2;
            i_2 = (_e24 + 1u);
        }
        loop_init_1 = false;
        uint _e9 = i_2;
        if ((_e9 < n_2)) {
        } else {
            break;
        }
        {
            float _e11 = period;
            uint _e12 = i_2;
            uint _e16 = i_2;
            float _e20 = spans[min(uint(naga_div(_e12, 4u)), 1u)][min(uint(naga_mod(_e16, 4u)), 3u)];
            period = (_e11 + max(_e20, 0.0));
        }
    }
    float _e27 = period;
    return _e27;
}

float naga_mod(float lhs, float rhs) {
    return lhs - rhs * trunc(lhs / rhs);
}

bool dash_pattern_on(float dist_px, float4 dash_1[2], uint count_1)
{
    float4 spans_1[2] = (float4[2])0;
    float acc = 0.0;
    uint i_3 = 0u;
    bool local_39 = (bool)0;

    if ((count_1 == 0u)) {
        return true;
    }
    spans_1 = dash_1;
    uint n_3 = min(count_1, 8u);
    const float _e9 = dash_period(dash_1, count_1);
    if ((_e9 <= 0.0)) {
        return true;
    }
    float phase = naga_mod((naga_mod(dist_px, _e9) + _e9), _e9);
    uint2 loop_bound_2 = uint2(4294967295u, 4294967295u);
    bool loop_init_2 = true;
    while(true) {
        if (all(loop_bound_2 == uint2(0u, 0u))) { break; }
        loop_bound_2 -= uint2(loop_bound_2.y == 0u, 1u);
        if (!loop_init_2) {
            uint _e50 = i_3;
            i_3 = (_e50 + 1u);
        }
        loop_init_2 = false;
        uint _e20 = i_3;
        if ((_e20 < n_3)) {
        } else {
            break;
        }
        {
            float _e22 = acc;
            uint _e23 = i_3;
            uint _e27 = i_3;
            float _e31 = spans_1[min(uint(naga_div(_e23, 4u)), 1u)][min(uint(naga_mod(_e27, 4u)), 3u)];
            float end_1 = (_e22 + max(_e31, 0.0));
            acc = end_1;
            if (!((phase <= end_1))) {
                uint _e39 = i_3;
                local_39 = (_e39 == (n_3 - 1u));
            } else {
                local_39 = true;
            }
            bool _e44 = local_39;
            if (_e44) {
                uint _e45 = i_3;
                return ((_e45 & 1u) == 0u);
            }
        }
    }
    return true;
}

float arc_dash_phase(uint2 origin, float period_1)
{
    if (!((period_1 > 0.0))) {
        return 0.0;
    }
    const uint _e6 = arc_divisor(period_1);
    const ArcDivision _e7 = arc_divide(origin, _e6);
    return (float(_e7.remainder) / ARC_UNITS_PER_PX);
}

int naga_f2i32(float value) {
    return int(clamp(value, -2147483600.0, 2147483500.0));
}

float arc_noise(uint2 origin_1, float offset_px, float wavelength_px, uint seed_2)
{
    const ArcCell _e4 = arc_cell(origin_1, wavelength_px);
    float t_25 = (_e4.fraction + (offset_px / wavelength_px));
    float k_4 = floor(t_25);
    const float _e14 = sketch_noise_lattice((_e4.index + uint(naga_f2i32(k_4))), (t_25 - k_4), seed_2);
    return _e14;
}

float sketch_line_offset_from(uint2 origin_2, float offset_px_1, float amplitude_px, float wavelength_px_1, uint seed_3)
{
    if (!((wavelength_px_1 > 0.0))) {
        return 0.0;
    }
    const float _e11 = arc_noise(origin_2, offset_px_1, wavelength_px_1, seed_3);
    return (max(amplitude_px, 0.0) * _e11);
}

uint step_piece_count(uint mode)
{
    bool local_40 = (bool)0;

    uint arc_11 = (mode >> LINE_ARC_SHIFT);
    if ((arc_11 > 0u)) {
        return arc_11;
    }
    uint step_ = (mode & LINE_STEP_MASK);
    if (!((step_ == LINE_STEP_PRE))) {
        local_40 = (step_ == LINE_STEP_POST);
    } else {
        local_40 = true;
    }
    bool _e15 = local_40;
    if (_e15) {
        return 2u;
    }
    if ((step_ == LINE_STEP_MID)) {
        return 3u;
    }
    return 1u;
}

StepPiece step_piece_point(StepPiece p)
{
    StepPiece q = (StepPiece)0;
    bool local_41 = (bool)0;

    q = p;
    if (all((p.x0_ == p.x1_))) {
        local_41 = all((p.y0_ == p.y1_));
    } else {
        local_41 = false;
    }
    bool _e13 = local_41;
    if (_e13) {
        q.axis = STEP_AXIS_POINT;
    }
    StepPiece _e16 = q;
    const StepPiece steppiece = _e16;
    return steppiece;
}

StepPiece step_piece(float2 xa, float2 ya, float2 xb, float2 yb, uint mode_1, uint k_1)
{
    StepPiece p_1 = (StepPiece)0;

    p_1.x0_ = xa;
    p_1.y0_ = ya;
    p_1.x1_ = xb;
    p_1.y1_ = yb;
    p_1.axis = STEP_AXIS_NONE;
    uint arc_12 = (mode_1 >> LINE_ARC_SHIFT);
    if ((arc_12 > 0u)) {
        float t0_ = (float(k_1) / float(arc_12));
        float t1_ = (float((k_1 + 1u)) / float(arc_12));
        p_1.x0_ = lerp(xa, xb, t0_);
        p_1.y0_ = lerp(ya, yb, t0_);
        p_1.x1_ = lerp(xa, xb, t1_);
        p_1.y1_ = lerp(ya, yb, t1_);
        StepPiece _e33 = p_1;
        const StepPiece _e34 = step_piece_point(_e33);
        const StepPiece steppiece_1 = _e34;
        return steppiece_1;
    }
    uint step_1 = (mode_1 & LINE_STEP_MASK);
    if ((step_1 == LINE_STEP_PRE)) {
        if ((k_1 == 0u)) {
            p_1.x1_ = xa;
            p_1.axis = STEP_AXIS_X;
        } else {
            p_1.y0_ = yb;
            p_1.axis = STEP_AXIS_Y;
        }
    } else {
        if ((step_1 == LINE_STEP_POST)) {
            if ((k_1 == 0u)) {
                p_1.y1_ = ya;
                p_1.axis = STEP_AXIS_Y;
            } else {
                p_1.x0_ = xb;
                p_1.axis = STEP_AXIS_X;
            }
        } else {
            if ((step_1 == LINE_STEP_MID)) {
                float2 xm = ((xa + xb) * 0.5);
                if ((k_1 == 0u)) {
                    p_1.x1_ = xm;
                    p_1.y1_ = ya;
                    p_1.axis = STEP_AXIS_Y;
                } else {
                    if ((k_1 == 1u)) {
                        p_1.x0_ = xm;
                        p_1.x1_ = xm;
                        p_1.axis = STEP_AXIS_X;
                    } else {
                        p_1.x0_ = xm;
                        p_1.y0_ = yb;
                        p_1.axis = STEP_AXIS_Y;
                    }
                }
            }
        }
    }
    StepPiece _e78 = p_1;
    const StepPiece _e79 = step_piece_point(_e78);
    const StepPiece steppiece_2 = _e79;
    return steppiece_2;
}

float2 step_piece_end(Transform t_15, StepPiece p_2, float2 a_9, float2 b_7)
{
    if ((p_2.axis == STEP_AXIS_POINT)) {
        return a_9;
    }
    if ((t_15.polar_angle.x > 0.5)) {
        return b_7;
    }
    if ((p_2.axis == STEP_AXIS_X)) {
        return float2(a_9.x, b_7.y);
    }
    if ((p_2.axis == STEP_AXIS_Y)) {
        return float2(b_7.x, a_9.y);
    }
    return b_7;
}

float2 step_piece_dir(Transform t_16, StepPiece p_3, float2 dir)
{
    if ((p_3.axis == STEP_AXIS_POINT)) {
        return float2(0.0, 0.0);
    }
    if ((t_16.polar_angle.x > 0.5)) {
        return dir;
    }
    if ((p_3.axis == STEP_AXIS_X)) {
        return float2(0.0, sign(dir.y));
    }
    if ((p_3.axis == STEP_AXIS_Y)) {
        return float2(sign(dir.x), 0.0);
    }
    return dir;
}

float step_piece_len_px(Transform t_17, StepPiece p_4)
{
    const float2 _e4 = data_to_px(t_17, p_4.x0_, p_4.y0_);
    const float2 _e7 = data_to_px(t_17, p_4.x1_, p_4.y1_);
    const float2 _e8 = step_piece_end(t_17, p_4, _e4, _e7);
    return distance(_e4, _e8);
}

bool area_segment_drawn(Transform t_18, float2 xa_1, float2 ya_1, float2 xb_1, float2 yb_1, float2 base_a, float2 base_b, bool to_series, float2 baseline)
{
    bool drawn = true;
    uint i_4 = 0u;

    uint samples = (to_series ? 4u : 2u);
    uint2 loop_bound_3 = uint2(4294967295u, 4294967295u);
    bool loop_init_3 = true;
    while(true) {
        if (all(loop_bound_3 == uint2(0u, 0u))) { break; }
        loop_bound_3 -= uint2(loop_bound_3.y == 0u, 1u);
        if (!loop_init_3) {
            uint _e33 = i_4;
            i_4 = (_e33 + 1u);
        }
        loop_init_3 = false;
        uint _e16 = i_4;
        if ((_e16 < samples)) {
        } else {
            break;
        }
        {
            uint _e18 = i_4;
            bool at_b_1 = ((_e18 & 1u) != 0u);
            uint _e25 = i_4;
            float2 y_3 = ((_e25 >= 2u) ? (at_b_1 ? base_b : base_a) : (at_b_1 ? yb_1 : ya_1));
            bool _e29 = drawn;
            const bool _e31 = sample_valid(t_18, (at_b_1 ? xb_1 : xa_1), y_3);
            drawn = (_e29 & _e31);
        }
    }
    if (!(to_series)) {
        bool _e37 = drawn;
        const bool _e39 = sample_finite(baseline.x);
        const bool _e42 = sample_finite(baseline.y);
        drawn = ((_e37 & _e39) & _e42);
    }
    bool _e44 = drawn;
    return _e44;
}

AreaPiece ConstructAreaPiece(StepPiece arg0, StepPiece arg1) {
    AreaPiece ret = (AreaPiece)0;
    ret.top = arg0;
    ret.bottom = arg1;
    return ret;
}

AreaPiece area_piece(float2 xa_2, float2 ya_2, float2 xb_2, float2 yb_2, float2 base_a_1, float2 base_b_1, bool to_series_1, float2 baseline_1, uint mode_2, uint k_2)
{
    const StepPiece _e10 = step_piece(xa_2, ya_2, xb_2, yb_2, mode_2, k_2);
    float2 base_ya = (to_series_1 ? base_a_1 : baseline_1);
    float2 base_yb = (to_series_1 ? base_b_1 : baseline_1);
    const StepPiece _e13 = step_piece(xa_2, base_ya, xb_2, base_yb, mode_2, k_2);
    const AreaPiece areapiece = ConstructAreaPiece(_e10, _e13);
    return areapiece;
}

float area_baseline_ndc_y(Transform t_19, float2 base_2)
{
    const float _e3 = axis_baseline_ndc(t_19, base_2, 1u);
    return _e3;
}

float2 area_corner_ndc(Transform t_20, AreaPiece piece_2, bool at_b, bool on_base, bool to_series_2)
{
    bool local_42 = (bool)0;
    bool local_43 = (bool)0;
    float2 ndc_1 = (float2)0;
    bool local_44 = (bool)0;

    float2 x_3 = (at_b ? piece_2.top.x1_ : piece_2.top.x0_);
    float2 y_top = (at_b ? piece_2.top.y1_ : piece_2.top.y0_);
    float2 y_base = (at_b ? piece_2.bottom.y1_ : piece_2.bottom.y0_);
    if (!(to_series_2)) {
        local_42 = (t_20.polar_angle.x > 0.5);
    } else {
        local_42 = true;
    }
    bool projects_base = local_42;
    if (on_base) {
        local_43 = projects_base;
    } else {
        local_43 = false;
    }
    bool _e32 = local_43;
    const float2 _e34 = data_to_ndc(t_20, x_3, (_e32 ? y_base : y_top));
    ndc_1 = _e34;
    if (on_base) {
        local_44 = !(projects_base);
    } else {
        local_44 = false;
    }
    bool _e40 = local_44;
    if (_e40) {
        const float _e42 = area_baseline_ndc_y(t_20, y_base);
        ndc_1.y = _e42;
    }
    float2 _e43 = ndc_1;
    return _e43;
}

float2 star_pool_pair(uint base_3, uint i_5)
{
    uint j_1 = (base_3 + (i_5 * 2u));
    float _e7 = asfloat(star_pool.Load(j_1*4));
    float _e12 = asfloat(star_pool.Load((j_1 + 1u)*4));
    return float2(_e7, _e12);
}

uint arc_walk_segment(uint n_1, uint2 arc_here)
{
    uint lo = 0u;
    uint hi = (uint)0;

    hi = (n_1 - 1u);
    uint2 loop_bound_4 = uint2(4294967295u, 4294967295u);
    while(true) {
        if (all(loop_bound_4 == uint2(0u, 0u))) { break; }
        loop_bound_4 -= uint2(loop_bound_4.y == 0u, 1u);
        uint _e7 = hi;
        uint _e8 = lo;
        if (((_e7 - _e8) <= 1u)) {
            break;
        }
        uint _e12 = lo;
        uint _e13 = hi;
        uint mid_1 = ((_e12 + _e13) >> 1u);
        uint2 _e19 = asuint(star_arc.Load2(mid_1*8));
        const bool _e20 = arc_less(arc_here, _e19);
        if (!(_e20)) {
            lo = mid_1;
        } else {
            hi = mid_1;
        }
    }
    uint _e22 = lo;
    return _e22;
}

uint line_step_mode()
{
    uint _e2 = style.primitive_flags;
    uint step_2 = ((_e2 >> LINE_STEP_SHIFT) & LINE_STEP_MASK);
    float _e10 = transform.polar_extent.z;
    uint arc_13 = naga_f2u32(max(_e10, 0.0));
    return (step_2 | (arc_13 << LINE_ARC_SHIFT));
}

float step_prefix_px(Transform t_21, VsIn in_17, uint mode_3, uint k_3)
{
    float total = 0.0;
    uint j = 0u;

    uint2 loop_bound_5 = uint2(4294967295u, 4294967295u);
    bool loop_init_4 = true;
    while(true) {
        if (all(loop_bound_5 == uint2(0u, 0u))) { break; }
        loop_bound_5 -= uint2(loop_bound_5.y == 0u, 1u);
        if (!loop_init_4) {
            uint _e19 = j;
            j = (_e19 + 1u);
        }
        loop_init_4 = false;
        uint _e8 = j;
        if ((_e8 < k_3)) {
        } else {
            break;
        }
        {
            float _e10 = total;
            uint _e15 = j;
            const StepPiece _e16 = step_piece(in_17.x_a, in_17.y_a, in_17.x_b, in_17.y_b, mode_3, _e15);
            const float _e17 = step_piece_len_px(t_21, _e16);
            total = (_e10 + _e17);
        }
    }
    float _e22 = total;
    return _e22;
}

StripSlot strip_slot(uint vid_11, uint per_piece)
{
    StripSlot slot_2 = (StripSlot)0;

    uint block = naga_div(vid_11, (per_piece + 2u));
    uint r = naga_mod(vid_11, (per_piece + 2u));
    slot_2.piece = block;
    slot_2.local = r;
    if ((r == per_piece)) {
        slot_2.local = (per_piece - 1u);
    }
    if ((r == (per_piece + 1u))) {
        slot_2.piece = (block + 1u);
        slot_2.local = 0u;
    }
    StripSlot _e23 = slot_2;
    const StripSlot stripslot = _e23;
    return stripslot;
}

float2x2 clip_solid_segment(float2 first, float2 second, float2 pad)
{
    float2 a_10 = (float2)0;
    float2 b_8 = (float2)0;
    uint plane = 0u;
    bool local_45 = (bool)0;
    float2 intersection = (float2)0;

    a_10 = first;
    b_8 = second;
    uint2 loop_bound_6 = uint2(4294967295u, 4294967295u);
    bool loop_init_5 = true;
    while(true) {
        if (all(loop_bound_6 == uint2(0u, 0u))) { break; }
        loop_bound_6 -= uint2(loop_bound_6.y == 0u, 1u);
        if (!loop_init_5) {
            uint _e69 = plane;
            plane = (_e69 + 1u);
        }
        loop_init_5 = false;
        uint _e7 = plane;
        if ((_e7 < 4u)) {
        } else {
            break;
        }
        {
            uint _e10 = plane;
            uint axis_4 = naga_div(_e10, 2u);
            uint _e13 = plane;
            bool upper = ((_e13 & 1u) != 0u);
            float bound = (upper ? (1.0 + pad[min(uint(axis_4), 1u)]) : (-1.0 - pad[min(uint(axis_4), 1u)]));
            float _e26 = a_10[min(uint(axis_4), 1u)];
            float _e29 = a_10[min(uint(axis_4), 1u)];
            bool a_out = (upper ? (_e29 > bound) : (_e26 < bound));
            float _e33 = b_8[min(uint(axis_4), 1u)];
            float _e36 = b_8[min(uint(axis_4), 1u)];
            bool b_out = (upper ? (_e36 > bound) : (_e33 < bound));
            if (a_out) {
                local_45 = b_out;
            } else {
                local_45 = false;
            }
            bool _e42 = local_45;
            if (_e42) {
                return float2x2((2.0).xx, (2.0).xx);
            }
            if ((a_out != b_out)) {
                float2 _e49 = a_10;
                float2 _e50 = b_8;
                float2 inside = (a_out ? _e50 : _e49);
                float2 _e52 = b_8;
                float2 _e53 = a_10;
                float2 outside_1 = (a_out ? _e53 : _e52);
                float t_26 = ((bound - inside[min(uint(axis_4), 1u)]) / (outside_1[min(uint(axis_4), 1u)] - inside[min(uint(axis_4), 1u)]));
                intersection = (inside + ((outside_1 - inside) * t_26));
                intersection[min(uint(axis_4), 1u)] = bound;
                if (a_out) {
                    float2 _e66 = intersection;
                    a_10 = _e66;
                } else {
                    float2 _e67 = intersection;
                    b_8 = _e67;
                }
            }
        }
    }
    float2 _e71 = a_10;
    float2 _e72 = b_8;
    return float2x2(_e71, _e72);
}

VsOut line_stroke_vertex(Transform t_22, VsIn in_18, VsArc arc_7, uint mode_4, StripSlot slot_3, StepPiece piece_3, float2 a_ndc_in, float2 b_ndc_in)
{
    float2 a_ndc = (float2)0;
    float2 b_ndc = (float2)0;
    VsOut out_7 = (VsOut)0;

    const uint _e11 = step_piece_count(mode_4);
    bool last_piece = ((slot_3.piece + 1u) == _e11);
    a_ndc = a_ndc_in;
    b_ndc = b_ndc_in;
    uint _e17 = style.dash_len;
    if ((_e17 == 0u)) {
        float2 _e22 = transform.pixel_to_ndc;
        float _e26 = style.line_width_px;
        float2 pad_1 = (abs(_e22) * (max(_e26, 1.0) + 2.0));
        float2 _e32 = a_ndc;
        float2 _e33 = b_ndc;
        const float2x2 _e34 = clip_solid_segment(_e32, _e33, pad_1);
        a_ndc = _e34[0];
        b_ndc = _e34[1];
    }
    float2 _e37 = a_ndc;
    float2 _e40 = transform.pixel_to_ndc;
    float2 a_px = (_e37 / _e40);
    float2 _e42 = b_ndc;
    float2 _e45 = transform.pixel_to_ndc;
    const float2 _e47 = step_piece_end(t_22, piece_3, a_px, (_e42 / _e45));
    float2 delta = (_e47 - a_px);
    float len_1 = length(delta);
    const float2 _e60 = step_piece_dir(t_22, piece_3, ((len_1 > 1e-6) ? (delta / (max(len_1, 1e-6)).xx) : float2(0.0, 0.0)));
    float2 normal_px = float2(-(_e60.y), _e60.x);
    float _e67 = style.line_width_px;
    float half_w_1 = (max(_e67, 1.0) * 0.5);
    uint _e75 = style.dash_len;
    float aa_extent = ((_e75 > 0u) ? 0.0 : LINE_AA_EXTENT_PX);
    float geom_half_w = (half_w_1 + aa_extent);
    bool at_b_2 = (slot_3.local >= 2u);
    bool on_pos = ((slot_3.local & 1u) == 1u);
    float2 center_px = (at_b_2 ? _e47 : a_px);
    float side_1 = (on_pos ? 1.0 : -1.0);
    float cap_2 = (at_b_2 ? geom_half_w : -(geom_half_w));
    float2 corner_px = ((center_px + (_e60 * cap_2)) + ((normal_px * geom_half_w) * side_1));
    float2 _e102 = transform.pixel_to_ndc;
    float2 corner_ndc = (corner_px * _e102);
    float4 _e107[2] = style.dash;
    uint _e110 = style.dash_len;
    const float _e111 = dash_period(_e107, _e110);
    const float _e112 = arc_dash_phase(arc_7.arc_a, _e111);
    const float _e114 = step_prefix_px(t_22, in_18, mode_4, slot_3.piece);
    float arc_start = (_e112 + _e114);
    const float _e119 = arc_delta(arc_7.arc_b, arc_7.arc_a);
    float arc_end = (last_piece ? (_e112 + _e119) : (arc_start + len_1));
    out_7.pos = float4(corner_ndc, 0.0, 1.0);
    float4 _e129 = out_7.pos;
    const float2 _e131 = polar_clip_offset(t_22, _e129.xy);
    out_7.polar_px = _e131;
    const float4 _e133 = polar_clip_limits(t_22);
    out_7.polar_limits = _e133;
    const float4 _e135 = polar_clip_sector(t_22);
    out_7.polar_sector = _e135;
    out_7.dist_px = (at_b_2 ? (arc_end + half_w_1) : (arc_start - half_w_1));
    out_7.along_px = (at_b_2 ? (len_1 + geom_half_w) : -(geom_half_w));
    out_7.side_px = (geom_half_w * side_1);
    out_7.segment_len_px = len_1;
    VsOut _e147 = out_7;
    const VsOut vsout = _e147;
    return vsout;
}

VsOut line_vertex(VsIn in_19, VsArc arc_8, uint vid_12)
{
    bool local_46 = (bool)0;
    VsOut masked_5 = (VsOut)0;

    Transform tf = transform;
    const bool _e7 = sample_valid(tf, in_19.x_a, in_19.y_a);
    if (!(!(_e7))) {
        const bool _e14 = sample_valid(tf, in_19.x_b, in_19.y_b);
        local_46 = !(_e14);
    } else {
        local_46 = true;
    }
    bool _e17 = local_46;
    if (_e17) {
        masked_5.pos = float4(2.0, 2.0, 0.0, 1.0);
        VsOut _e25 = masked_5;
        const VsOut vsout_1 = _e25;
        return vsout_1;
    }
    const uint _e26 = line_step_mode();
    const StripSlot _e28 = strip_slot(vid_12, 4u);
    const StepPiece _e34 = step_piece(in_19.x_a, in_19.y_a, in_19.x_b, in_19.y_b, _e26, _e28.piece);
    const float2 _e37 = data_to_ndc(tf, _e34.x0_, _e34.y0_);
    const float2 _e40 = data_to_ndc(tf, _e34.x1_, _e34.y1_);
    const float2 _e41 = step_piece_end(tf, _e34, _e37, _e40);
    const VsOut _e42 = line_stroke_vertex(tf, in_19, arc_8, _e26, _e28, _e34, _e37, _e41);
    const VsOut vsout_2 = _e42;
    return vsout_2;
}

VsOut line_3d_vertex(VsIn in_20, VsArc arc_9, VsZ z_4, uint vid_13)
{
    bool local_47 = (bool)0;
    VsOut masked_6 = (VsOut)0;
    StepPiece piece_4 = (StepPiece)0;
    VsOut out_8 = (VsOut)0;

    Transform tf_1 = transform;
    const bool _e9 = view3d_point_valid(tf_1, in_20.x_a, in_20.y_a, z_4.z_a);
    if (!(!(_e9))) {
        const bool _e17 = view3d_point_valid(tf_1, in_20.x_b, in_20.y_b, z_4.z_b);
        local_47 = !(_e17);
    } else {
        local_47 = true;
    }
    bool _e20 = local_47;
    if (_e20) {
        masked_6.pos = float4(2.0, 2.0, 0.0, 1.0);
        VsOut _e28 = masked_6;
        const VsOut vsout_3 = _e28;
        return vsout_3;
    }
    const StripSlot _e30 = strip_slot(vid_13, 4u);
    const StepPiece _e37 = step_piece(in_20.x_a, in_20.y_a, in_20.x_b, in_20.y_b, LINE_STEP_LINEAR, _e30.piece);
    piece_4 = _e37;
    piece_4.axis = STEP_AXIS_NONE;
    float _e43 = style.line_width_px;
    float half_w_2 = (max(_e43, 1.0) * 0.5);
    const float3 _e51 = view3d_point_t(in_20.x_a, in_20.y_a, z_4.z_a);
    const float3 _e55 = view3d_point_t(in_20.x_b, in_20.y_b, z_4.z_b);
    const float4 _e56 = project_box(_e51);
    const float4 _e57 = project_box_front(_e51, half_w_2);
    const float4 _e58 = clip_at_depth(_e56, _e57);
    const float4 _e59 = project_box(_e55);
    const float4 _e60 = project_box_front(_e55, half_w_2);
    const float4 _e61 = clip_at_depth(_e59, _e60);
    StepPiece _e63 = piece_4;
    const VsOut _e72 = line_stroke_vertex(tf_1, in_20, arc_9, LINE_STEP_LINEAR, _e30, _e63, (_e58.xy / (_e58.w).xx), (_e61.xy / (_e61.w).xx));
    out_8 = _e72;
    out_8.pos.z = ((_e30.local >= 2u) ? (_e61.z / _e61.w) : (_e58.z / _e58.w));
    VsOut _e86 = out_8;
    const VsOut vsout_4 = _e86;
    return vsout_4;
}

float stroke_alpha(VsOut in_21)
{
    float _e3 = style.line_width_px;
    float half_w_3 = (max(_e3, 1.0) * 0.5);
    const float _e11 = line_stroke_distance(in_21.along_px, in_21.side_px, in_21.segment_len_px, half_w_3);
    float _e12 = fwidth(_e11);
    float aa = max(_e12, 0.5);
    return (1.0 - smoothstep(-(aa), aa, _e11));
}

float dash_alpha(VsOut in_22)
{
    float4 _e4[2] = style.dash;
    uint _e7 = style.dash_len;
    const bool _e8 = dash_pattern_on(in_22.dist_px, _e4, _e7);
    return (_e8 ? 1.0 : 0.0);
}

float4 line_fragment_color(VsOut in_23, float4 color_1)
{
    const float _e2 = stroke_alpha(in_23);
    const float _e3 = dash_alpha(in_23);
    float alpha = (_e2 * _e3);
    if ((alpha <= 0.0)) {
        discard;
    }
    return (color_1 * alpha);
}

float4 line_value_ramp(float t_23)
{
    uint n_4 = line_value_map.stop_count;
    if ((n_4 == 0u)) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }
    if ((n_4 == 1u)) {
        float4 _e15 = asfloat(line_value_stops.Load4(0));
        return _e15;
    }
    const float2 _e16 = ramp_segment(t_23, n_4);
    uint index_4 = naga_f2u32(_e16.x);
    float4 _e21 = asfloat(line_value_stops.Load4(index_4*16));
    float4 _e26 = asfloat(line_value_stops.Load4((index_4 + 1u)*16));
    const float4 _e28 = ramp_blend(_e21, _e26, _e16.y);
    return _e28;
}

float4 line_value_color(float2 zv_3)
{
    uint _e3 = line_value_map.flags;
    if (((_e3 & VALUE_MAP_COLOR) == 0u)) {
        float4 _e10 = style.color_premul;
        return _e10;
    }
    float2 _e13 = line_value_map.z_min;
    float2 _e16 = line_value_map.z_max;
    uint _e19 = line_value_map.flags;
    const float _e24 = ramp_t(zv_3, _e13, _e16, ((_e19 & VALUE_MAP_LOG_Z) != 0u));
    if ((_e24 < 0.0)) {
        float4 _e29 = line_value_map.nan_color_premul;
        return _e29;
    }
    const float4 _e30 = line_value_ramp(_e24);
    return float4((_e30.xyz * _e30.w), _e30.w);
}

float2 area_baseline()
{
    float _e4 = style.dash[1].x;
    float _e9 = style.dash[1].y;
    return float2(_e4, _e9);
}

float cons_structure_scale()
{
    float _e4 = transform.style_params[2].x;
    return max(_e4, 0.001);
}

float cons_clump(uint2 origin_3, float offset_px_2, uint seed_4)
{
    const float _e4 = cons_structure_scale();
    float wavelength = (CONS_CLUMP_WAVELENGTH_PX * _e4);
    const float _e8 = arc_noise(origin_3, offset_px_2, wavelength, (seed_4 ^ 49421u));
    return (1.0 + (0.65 * _e8));
}

float cons_pop(uint2 origin_4, float offset_px_3, uint seed_5)
{
    const float _e4 = cons_structure_scale();
    float wavelength_1 = (CONS_CLUMP_WAVELENGTH_PX * _e4);
    const float _e8 = arc_noise(origin_4, offset_px_3, wavelength_1, (seed_5 ^ 2315u));
    return (0.5 + (0.5 * _e8));
}

float cons_h(uint id, uint salt, uint seed_6)
{
    const float _e4 = sketch_hash01_(id, (seed_6 ^ salt));
    return _e4;
}

float cons_star_pitch()
{
    const float _e0 = cons_structure_scale();
    return max((0.5 * _e0), 0.001);
}

float2 parallel_value(uint base_4, uint row)
{
    uint lane = (base_4 + (row * 2u));
    float _e7 = asfloat(parallel_pool.Load(lane*4));
    float _e12 = asfloat(parallel_pool.Load((lane + 1u)*4));
    return float2(_e7, _e12);
}

ParallelEnd ConstructParallelEnd(float arg0, bool arg1) {
    ParallelEnd ret = (ParallelEnd)0;
    ret.f = arg0;
    ret.valid = arg1;
    return ret;
}

ParallelEnd parallel_fraction(ParallelAxis axis_3, float2 v_5)
{
    bool local_48 = (bool)0;
    float f_1 = (float)0;

    const bool _e3 = sample_finite(v_5.x);
    if (!(!(_e3))) {
        const bool _e9 = sample_finite(v_5.y);
        local_48 = !(_e9);
    } else {
        local_48 = true;
    }
    bool _e12 = local_48;
    if (_e12) {
        const ParallelEnd parallelend = ConstructParallelEnd(0.0, false);
        return parallelend;
    }
    if (((axis_3.mode & PARALLEL_AXIS_LOG) != 0u)) {
        float value_4 = (v_5.x + v_5.y);
        if (!((value_4 > 0.0))) {
            const ParallelEnd parallelend_1 = ConstructParallelEnd(0.0, false);
            return parallelend_1;
        }
        f_1 = (((log(value_4) / 2.3025851) - (axis_3.lo.x + axis_3.lo.y)) * axis_3.span_inv);
    } else {
        f_1 = (((v_5.x - axis_3.lo.x) + (v_5.y - axis_3.lo.y)) * axis_3.span_inv);
    }
    float _e53 = f_1;
    float _e54 = f_1;
    const ParallelEnd parallelend_2 = ConstructParallelEnd((((axis_3.mode & PARALLEL_AXIS_INVERTED) != 0u) ? (1.0 - _e54) : _e53), true);
    return parallelend_2;
}

bool parallel_end_valid(ParallelEnd end)
{
    bool local_49 = (bool)0;

    if (end.valid) {
        const bool _e5 = sample_finite(end.f);
        local_49 = _e5;
    } else {
        local_49 = false;
    }
    bool _e7 = local_49;
    return _e7;
}

uint2 parallel_segment(uint inst_3)
{
    uint _e3 = parallel_params.axes;
    uint segments = (max(_e3, 2u) - 1u);
    return uint2(naga_div(inst_3, segments), naga_mod(inst_3, segments));
}

ParallelAxis ConstructParallelAxis(float2 arg0, float arg1, uint arg2) {
    ParallelAxis ret = (ParallelAxis)0;
    ret.lo = arg0;
    ret.span_inv = arg1;
    ret.mode = arg2;
    return ret;
}

VsOut parallel_stroke(uint inst_4, uint vid_14)
{
    bool local_50 = (bool)0;
    VsOut masked_7 = (VsOut)0;
    VsIn in_24 = (VsIn)0;
    VsArc arc_10 = (VsArc)0;

    Transform tf_2 = transform;
    const uint2 _e4 = parallel_segment(inst_4);
    uint row_2 = _e4.x;
    uint i_7 = _e4.y;
    ParallelAxis _e9 = ConstructParallelAxis(asfloat(parallel_axes.Load2(i_7*16+0)), asfloat(parallel_axes.Load(i_7*16+8)), asuint(parallel_axes.Load(i_7*16+12)));
    uint _e12 = asuint(parallel_lanes.Load(i_7*4));
    const float2 _e13 = parallel_value(_e12, row_2);
    const ParallelEnd _e14 = parallel_fraction(_e9, _e13);
    ParallelAxis _e19 = ConstructParallelAxis(asfloat(parallel_axes.Load2((i_7 + 1u)*16+0)), asfloat(parallel_axes.Load((i_7 + 1u)*16+8)), asuint(parallel_axes.Load((i_7 + 1u)*16+12)));
    uint _e24 = asuint(parallel_lanes.Load((i_7 + 1u)*4));
    const float2 _e25 = parallel_value(_e24, row_2);
    const ParallelEnd _e26 = parallel_fraction(_e19, _e25);
    const bool _e27 = parallel_end_valid(_e14);
    if (!(!(_e27))) {
        const bool _e32 = parallel_end_valid(_e26);
        local_50 = !(_e32);
    } else {
        local_50 = true;
    }
    bool _e35 = local_50;
    if (_e35) {
        masked_7.pos = float4(2.0, 2.0, 0.0, 1.0);
        VsOut _e43 = masked_7;
        const VsOut vsout_5 = _e43;
        return vsout_5;
    }
    in_24.x_a = float2(float(i_7), 0.0);
    in_24.y_a = float2(_e14.f, 0.0);
    in_24.x_b = float2(float((i_7 + 1u)), 0.0);
    in_24.y_b = float2(_e26.f, 0.0);
    arc_10.arc_a = uint2(0u, 0u);
    arc_10.arc_b = uint2(0u, 0u);
    const StripSlot _e73 = strip_slot(vid_14, 4u);
    float2 _e75 = in_24.x_a;
    float2 _e77 = in_24.y_a;
    float2 _e79 = in_24.x_b;
    float2 _e81 = in_24.y_b;
    const StepPiece _e84 = step_piece(_e75, _e77, _e79, _e81, LINE_STEP_LINEAR, _e73.piece);
    float2 _e86 = in_24.x_a;
    float2 _e88 = in_24.y_a;
    const float2 _e89 = data_to_ndc(tf_2, _e86, _e88);
    float2 _e91 = in_24.x_b;
    float2 _e93 = in_24.y_b;
    const float2 _e94 = data_to_ndc(tf_2, _e91, _e93);
    VsIn _e95 = in_24;
    VsArc _e96 = arc_10;
    const VsOut _e98 = line_stroke_vertex(tf_2, _e95, _e96, LINE_STEP_LINEAR, _e73, _e84, _e89, _e94);
    const VsOut vsout_6 = _e98;
    return vsout_6;
}

ParallelVsOut parallel_out(VsOut stroke_2, float4 color_2)
{
    ParallelVsOut out_9 = (ParallelVsOut)0;

    out_9.pos = stroke_2.pos;
    out_9.dist_px = stroke_2.dist_px;
    out_9.along_px = stroke_2.along_px;
    out_9.side_px = stroke_2.side_px;
    out_9.segment_len_px = stroke_2.segment_len_px;
    out_9.polar_px = stroke_2.polar_px;
    out_9.polar_limits = stroke_2.polar_limits;
    out_9.polar_sector = stroke_2.polar_sector;
    out_9.color_premul = color_2;
    ParallelVsOut _e20 = out_9;
    const ParallelVsOut parallelvsout = _e20;
    return parallelvsout;
}

float4 parallel_row_color(uint row_1)
{
    bool local_51 = (bool)0;

    uint _e3 = parallel_params.flags;
    if (((_e3 & PARALLEL_COLOR) == 0u)) {
        float4 _e10 = style.color_premul;
        return _e10;
    }
    uint _e13 = parallel_params.color_lane;
    const float2 _e14 = parallel_value(_e13, row_1);
    const bool _e16 = ramp_finite(_e14.x);
    if (!(!(_e16))) {
        const bool _e22 = ramp_finite(_e14.y);
        local_51 = !(_e22);
    } else {
        local_51 = true;
    }
    bool _e25 = local_51;
    if (_e25) {
        float4 _e28 = line_value_map.nan_color_premul;
        return _e28;
    }
    const float4 _e29 = line_value_color(_e14);
    return _e29;
}

DataPickCandidate ZeroValueDataPickCandidate() {
    return (DataPickCandidate)0;
}

void figgy_zero_workgroup(uint local_index_2)
{
    if (FIGGY_EXPLICIT_WORKGROUP_ZERO) {
        parallel_pick_shared[min(uint(local_index_2), 63u)] = ZeroValueDataPickCandidate();
        GroupMemoryBarrierWithGroupSync();
        return;
    } else {
        return;
    }
}

DataPickCandidate ConstructDataPickCandidate(uint arg0, uint arg1, uint arg2, uint arg3, uint arg4, uint arg5, float arg6, uint arg7) {
    DataPickCandidate ret = (DataPickCandidate)0;
    ret.valid = arg0;
    ret.paint_order = arg1;
    ret.kind = arg2;
    ret.index0_ = arg3;
    ret.index1_ = arg4;
    ret.index2_ = arg5;
    ret.distance_px = arg6;
    ret.primitive_order = arg7;
    return ret;
}

DataPickCandidate parallel_pick_invalid()
{
    uint _e4 = data_pick_query.data.y;
    const DataPickCandidate datapickcandidate = ConstructDataPickCandidate(0u, _e4, 0u, 0u, 0u, 0u, 0.0, 0u);
    return datapickcandidate;
}

bool parallel_pick_better(DataPickCandidate candidate, DataPickCandidate incumbent)
{
    if ((candidate.valid == 0u)) {
        return false;
    }
    if ((incumbent.valid == 0u)) {
        return true;
    }
    if ((candidate.distance_px != incumbent.distance_px)) {
        return (candidate.distance_px < incumbent.distance_px);
    }
    return (candidate.index0_ < incumbent.index0_);
}

float parallel_segment_distance(float2 p_5, float2 a_11, float2 b_9)
{
    float2 d = (b_9 - a_11);
    float d2_ = dot(d, d);
    float t_27 = ((d2_ > 1e-12) ? clamp((dot((p_5 - a_11), d) / d2_), 0.0, 1.0) : 0.0);
    return length((p_5 - (a_11 + (d * t_27))));
}

DataPickCandidate parallel_pick_candidate(uint inst_5)
{
    bool local_52 = (bool)0;

    Transform tf_3 = transform;
    const uint2 _e3 = parallel_segment(inst_5);
    uint row_3 = _e3.x;
    uint i_8 = _e3.y;
    ParallelAxis _e8 = ConstructParallelAxis(asfloat(parallel_axes.Load2(i_8*16+0)), asfloat(parallel_axes.Load(i_8*16+8)), asuint(parallel_axes.Load(i_8*16+12)));
    uint _e11 = asuint(parallel_lanes.Load(i_8*4));
    const float2 _e12 = parallel_value(_e11, row_3);
    const ParallelEnd _e13 = parallel_fraction(_e8, _e12);
    ParallelAxis _e18 = ConstructParallelAxis(asfloat(parallel_axes.Load2((i_8 + 1u)*16+0)), asfloat(parallel_axes.Load((i_8 + 1u)*16+8)), asuint(parallel_axes.Load((i_8 + 1u)*16+12)));
    uint _e23 = asuint(parallel_lanes.Load((i_8 + 1u)*4));
    const float2 _e24 = parallel_value(_e23, row_3);
    const ParallelEnd _e25 = parallel_fraction(_e18, _e24);
    const bool _e26 = parallel_end_valid(_e13);
    if (!(!(_e26))) {
        const bool _e31 = parallel_end_valid(_e25);
        local_52 = !(_e31);
    } else {
        local_52 = true;
    }
    bool _e34 = local_52;
    if (_e34) {
        const DataPickCandidate _e35 = parallel_pick_invalid();
        const DataPickCandidate datapickcandidate_1 = _e35;
        return datapickcandidate_1;
    }
    const float2 _e42 = data_to_px(tf_3, float2(float(i_8), 0.0), float2(_e13.f, 0.0));
    const float2 _e51 = data_to_px(tf_3, float2(float((i_8 + 1u)), 0.0), float2(_e25.f, 0.0));
    float4 _e54 = data_pick_query.cursor_ndc_t;
    float2 _e58 = transform.pixel_to_ndc;
    float2 cursor = (_e54.xy / _e58);
    const float _e60 = parallel_segment_distance(cursor, _e42, _e51);
    float _e64 = data_pick_query.limits.x;
    if (!((_e60 <= _e64))) {
        const DataPickCandidate _e67 = parallel_pick_invalid();
        const DataPickCandidate datapickcandidate_2 = _e67;
        return datapickcandidate_2;
    }
    uint nearer = ((length((cursor - _e51)) < length((cursor - _e42))) ? (i_8 + 1u) : i_8);
    uint _e80 = data_pick_query.data.y;
    const DataPickCandidate datapickcandidate_3 = ConstructDataPickCandidate(1u, _e80, 0u, row_3, nearer, 0u, _e60, 0u);
    return datapickcandidate_3;
}

DataPickCandidate parallel_pick_fold(uint local_index_3, DataPickCandidate best_2)
{
    uint stride = 32u;

    parallel_pick_shared[min(uint(local_index_3), 63u)] = best_2;
    GroupMemoryBarrierWithGroupSync();
    uint2 loop_bound_7 = uint2(4294967295u, 4294967295u);
    bool loop_init_6 = true;
    while(true) {
        if (all(loop_bound_7 == uint2(0u, 0u))) { break; }
        loop_bound_7 -= uint2(loop_bound_7.y == 0u, 1u);
        if (!loop_init_6) {
            uint _e22 = stride;
            stride = naga_div(_e22, 2u);
        }
        loop_init_6 = false;
        uint _e6 = stride;
        if ((_e6 > 0u)) {
        } else {
            break;
        }
        {
            uint _e9 = stride;
            if ((local_index_3 < _e9)) {
                uint _e12 = stride;
                DataPickCandidate candidate_1 = parallel_pick_shared[min(uint((local_index_3 + _e12)), 63u)];
                DataPickCandidate _e18 = parallel_pick_shared[min(uint(local_index_3), 63u)];
                const bool _e19 = parallel_pick_better(candidate_1, _e18);
                if (_e19) {
                    parallel_pick_shared[min(uint(local_index_3), 63u)] = candidate_1;
                }
            }
            GroupMemoryBarrierWithGroupSync();
        }
    }
    DataPickCandidate _e27 = parallel_pick_shared[0];
    const DataPickCandidate datapickcandidate_4 = _e27;
    return datapickcandidate_4;
}

VertexOutput_vs_main vs_main(VsIn in_, VsArc arc, uint vid : SV_VertexID)
{
    const VsOut _e3 = line_vertex(in_, arc, vid);
    const VsOut vsout_7 = _e3;
    const VertexOutput_vs_main vsout_7_ = { vsout_7.dist_px, vsout_7.along_px, vsout_7.side_px, vsout_7.segment_len_px, vsout_7.polar_px, vsout_7.polar_limits, vsout_7.polar_sector, vsout_7.pos };
    return vsout_7_;
}

VertexOutput_vs_ternary vs_ternary(VsIn in_1, VsArc arc_1, VsTernaryC c, uint vid_1 : SV_VertexID)
{
    bool local = (bool)0;
    VsOut masked = (VsOut)0;
    StepPiece piece = (StepPiece)0;

    Transform tf_4 = transform;
    const bool _e9 = ternary_sample_valid(in_1.x_a, in_1.y_a, c.c_a);
    if (!(!(_e9))) {
        const bool _e17 = ternary_sample_valid(in_1.x_b, in_1.y_b, c.c_b);
        local = !(_e17);
    } else {
        local = true;
    }
    bool _e20 = local;
    if (_e20) {
        masked.pos = float4(2.0, 2.0, 0.0, 1.0);
        VsOut _e28 = masked;
        const VsOut vsout_8 = _e28;
        const VertexOutput_vs_ternary vsout_8_ = { vsout_8.dist_px, vsout_8.along_px, vsout_8.side_px, vsout_8.segment_len_px, vsout_8.polar_px, vsout_8.polar_limits, vsout_8.polar_sector, vsout_8.pos };
        return vsout_8_;
    }
    const StripSlot _e30 = strip_slot(vid_1, 4u);
    const StepPiece _e37 = step_piece(in_1.x_a, in_1.y_a, in_1.x_b, in_1.y_b, LINE_STEP_LINEAR, _e30.piece);
    piece = _e37;
    piece.axis = STEP_AXIS_NONE;
    const float2 _e44 = ternary_ndc(tf_4, in_1.x_a, in_1.y_a, c.c_a);
    const float2 _e48 = ternary_ndc(tf_4, in_1.x_b, in_1.y_b, c.c_b);
    StepPiece _e50 = piece;
    const VsOut _e51 = line_stroke_vertex(tf_4, in_1, arc_1, LINE_STEP_LINEAR, _e30, _e50, _e44, _e48);
    const VsOut vsout_9 = _e51;
    const VertexOutput_vs_ternary vsout_9_ = { vsout_9.dist_px, vsout_9.along_px, vsout_9.side_px, vsout_9.segment_len_px, vsout_9.polar_px, vsout_9.polar_limits, vsout_9.polar_sector, vsout_9.pos };
    return vsout_9_;
}

VertexOutput_vs_3d vs_3d(VsIn in_2, VsArc arc_2, VsZ z, uint vid_2 : SV_VertexID)
{
    const VsOut _e4 = line_3d_vertex(in_2, arc_2, z, vid_2);
    const VsOut vsout_10 = _e4;
    const VertexOutput_vs_3d vsout_10_ = { vsout_10.dist_px, vsout_10.along_px, vsout_10.side_px, vsout_10.segment_len_px, vsout_10.polar_px, vsout_10.polar_limits, vsout_10.polar_sector, vsout_10.pos };
    return vsout_10_;
}

VertexOutput_vs_3d_pick vs_3d_pick(VsIn in_3, VsArc arc_3, VsZ z_1, uint vid_3 : SV_VertexID, uint inst : SV_InstanceID)
{
    VsLinePickOut out_ = (VsLinePickOut)0;

    const VsOut _e5 = line_3d_vertex(in_3, arc_3, z_1, vid_3);
    out_.pos = _e5.pos;
    out_.dist_px = _e5.dist_px;
    out_.along_px = _e5.along_px;
    out_.side_px = _e5.side_px;
    out_.segment_len_px = _e5.segment_len_px;
    out_.index = inst;
    float _e20 = style.line_width_px;
    float half_w_4 = (max(_e20, 1.0) * 0.5);
    const float3 _e28 = view3d_point_t(in_3.x_a, in_3.y_a, z_1.z_a);
    const float3 _e32 = view3d_point_t(in_3.x_b, in_3.y_b, z_1.z_b);
    const float4 _e33 = project_box(_e28);
    const float4 _e34 = project_box_front(_e28, half_w_4);
    const float4 _e35 = clip_at_depth(_e33, _e34);
    const float4 _e36 = project_box(_e32);
    const float4 _e37 = project_box_front(_e32, half_w_4);
    const float4 _e38 = clip_at_depth(_e36, _e37);
    float2 a_12 = (_e35.xy / (_e35.w).xx);
    float2 ab = ((_e38.xy / (_e38.w).xx) - a_12);
    out_.chord_t = (dot(((_e5.pos.xy / (_e5.pos.w).xx) - a_12), ab) / max(dot(ab, ab), 1e-30));
    VsLinePickOut _e61 = out_;
    const VsLinePickOut vslinepickout = _e61;
    const VertexOutput_vs_3d_pick vslinepickout_1 = { vslinepickout.dist_px, vslinepickout.along_px, vslinepickout.side_px, vslinepickout.segment_len_px, vslinepickout.index, vslinepickout.chord_t, vslinepickout.pos };
    return vslinepickout_1;
}

VsOut ConstructVsOut(float4 arg0, float arg1, float arg2, float arg3, float arg4, float2 arg5, float4 arg6, float4 arg7) {
    VsOut ret = (VsOut)0;
    ret.pos = arg0;
    ret.dist_px = arg1;
    ret.along_px = arg2;
    ret.side_px = arg3;
    ret.segment_len_px = arg4;
    ret.polar_px = arg5;
    ret.polar_limits = arg6;
    ret.polar_sector = arg7;
    return ret;
}

uint4 fs_3d_pick(FragmentInput_fs_3d_pick fragmentinput_fs_3d_pick) : SV_Target0
{
    VsLinePickOut in_4 = { fragmentinput_fs_3d_pick.pos_4, fragmentinput_fs_3d_pick.dist_px_5, fragmentinput_fs_3d_pick.along_px_4, fragmentinput_fs_3d_pick.side_px_4, fragmentinput_fs_3d_pick.segment_len_px_4, fragmentinput_fs_3d_pick.index_2, fragmentinput_fs_3d_pick.chord_t_1 };
    VsOut v_6 = ConstructVsOut(in_4.pos, in_4.dist_px, in_4.along_px, in_4.side_px, in_4.segment_len_px, (0.0).xx, (0.0).xxxx, (0.0).xxxx);
    const float _e13 = stroke_alpha(v_6);
    const float _e14 = dash_alpha(v_6);
    if (((_e13 * _e14) < 0.5)) {
        discard;
    }
    uint nearer_1 = ((in_4.chord_t > 0.5) ? (in_4.index + 1u) : in_4.index);
    const uint _e26 = view3d_pick_id();
    return uint4(_e26, 1u, nearer_1, 0u);
}

float4 fs_main(FragmentInput_fs_main fragmentinput_fs_main) : SV_Target0
{
    VsOut in_5 = { fragmentinput_fs_main.pos_5, fragmentinput_fs_main.dist_px_6, fragmentinput_fs_main.along_px_5, fragmentinput_fs_main.side_px_5, fragmentinput_fs_main.segment_len_px_5, fragmentinput_fs_main.polar_px_3, fragmentinput_fs_main.polar_limits_3, fragmentinput_fs_main.polar_sector_3 };
    const bool _e4 = polar_fragment_visible(in_5.polar_px, in_5.polar_limits, in_5.polar_sector);
    if (!(_e4)) {
        discard;
    }
    float4 _e8 = style.color_premul;
    const float4 _e9 = line_fragment_color(in_5, _e8);
    return _e9;
}

float4 fs_3d(FragmentInput_fs_3d fragmentinput_fs_3d) : SV_Target0
{
    VsOut in_6 = { fragmentinput_fs_3d.pos_6, fragmentinput_fs_3d.dist_px_7, fragmentinput_fs_3d.along_px_6, fragmentinput_fs_3d.side_px_6, fragmentinput_fs_3d.segment_len_px_6, fragmentinput_fs_3d.polar_px_4, fragmentinput_fs_3d.polar_limits_4, fragmentinput_fs_3d.polar_sector_4 };
    const bool _e4 = polar_fragment_visible(in_6.polar_px, in_6.polar_limits, in_6.polar_sector);
    if (!(_e4)) {
        discard;
    }
    float4 _e8 = style.color_premul;
    const float4 _e9 = line_fragment_color(in_6, _e8);
    const float4 _e12 = depth_cue(_e9, in_6.pos.z);
    return _e12;
}

VertexOutput_vs_main_mapped vs_main_mapped(VsIn in_7, VsArc arc_4, VsValue value, uint vid_4 : SV_VertexID)
{
    MappedVsOut out_1 = (MappedVsOut)0;
    bool local_1 = (bool)0;
    bool local_2 = (bool)0;
    bool local_3 = (bool)0;

    Transform tf_5 = transform;
    const VsOut _e6 = line_vertex(in_7, arc_4, vid_4);
    out_1.pos = _e6.pos;
    out_1.dist_px = _e6.dist_px;
    out_1.along_px = _e6.along_px;
    out_1.side_px = _e6.side_px;
    out_1.segment_len_px = _e6.segment_len_px;
    out_1.polar_px = _e6.polar_px;
    out_1.polar_limits = _e6.polar_limits;
    out_1.polar_sector = _e6.polar_sector;
    const float2 _e26 = data_to_px(tf_5, in_7.x_a, in_7.y_a);
    const float2 _e29 = data_to_px(tf_5, in_7.x_b, in_7.y_b);
    float2 d_1 = (_e29 - _e26);
    float d2_1 = dot(d_1, d_1);
    float2 _e36 = transform.pixel_to_ndc;
    float f_3 = ((d2_1 > 1e-12) ? (dot(((_e6.pos.xy / _e36) - _e26), d_1) / d2_1) : 0.0);
    out_1.value = (value.value_a + ((value.value_b - value.value_a) * f_3));
    const bool _e54 = ramp_finite(value.value_a.x);
    if (_e54) {
        const bool _e59 = ramp_finite(value.value_a.y);
        local_1 = _e59;
    } else {
        local_1 = false;
    }
    bool _e61 = local_1;
    if (_e61) {
        const bool _e66 = ramp_finite(value.value_b.x);
        local_2 = _e66;
    } else {
        local_2 = false;
    }
    bool _e68 = local_2;
    if (_e68) {
        const bool _e73 = ramp_finite(value.value_b.y);
        local_3 = _e73;
    } else {
        local_3 = false;
    }
    bool ends_finite = local_3;
    out_1.value_missing = (ends_finite ? 0u : 1u);
    MappedVsOut _e80 = out_1;
    const MappedVsOut mappedvsout = _e80;
    const VertexOutput_vs_main_mapped mappedvsout_1 = { mappedvsout.dist_px, mappedvsout.along_px, mappedvsout.side_px, mappedvsout.segment_len_px, mappedvsout.polar_px, mappedvsout.polar_limits, mappedvsout.polar_sector, mappedvsout.value, mappedvsout.value_missing, mappedvsout.pos };
    return mappedvsout_1;
}

float4 fs_main_mapped(FragmentInput_fs_main_mapped fragmentinput_fs_main_mapped) : SV_Target0
{
    MappedVsOut in_8 = { fragmentinput_fs_main_mapped.pos_8, fragmentinput_fs_main_mapped.dist_px_9, fragmentinput_fs_main_mapped.along_px_8, fragmentinput_fs_main_mapped.side_px_8, fragmentinput_fs_main_mapped.segment_len_px_8, fragmentinput_fs_main_mapped.polar_px_6, fragmentinput_fs_main_mapped.polar_limits_6, fragmentinput_fs_main_mapped.polar_sector_6, fragmentinput_fs_main_mapped.value_2, fragmentinput_fs_main_mapped.value_missing_1 };
    VsOut stroke = (VsOut)0;
    bool local_4 = (bool)0;

    const bool _e4 = polar_fragment_visible(in_8.polar_px, in_8.polar_limits, in_8.polar_sector);
    if (!(_e4)) {
        discard;
    }
    stroke.pos = in_8.pos;
    stroke.dist_px = in_8.dist_px;
    stroke.along_px = in_8.along_px;
    stroke.side_px = in_8.side_px;
    stroke.segment_len_px = in_8.segment_len_px;
    stroke.polar_px = in_8.polar_px;
    stroke.polar_limits = in_8.polar_limits;
    stroke.polar_sector = in_8.polar_sector;
    uint _e25 = line_value_map.flags;
    bool mapped = ((_e25 & VALUE_MAP_COLOR) != 0u);
    const float4 _e31 = line_value_color(in_8.value);
    float4 _e34 = line_value_map.nan_color_premul;
    if (mapped) {
        local_4 = (in_8.value_missing != 0u);
    } else {
        local_4 = false;
    }
    bool _e41 = local_4;
    float4 color_3 = (_e41 ? _e34 : _e31);
    VsOut _e43 = stroke;
    const float4 _e44 = line_fragment_color(_e43, color_3);
    return _e44;
}

float4 fs_constellation_line(FragmentInput_fs_constellation_line fragmentinput_fs_constellation_line) : SV_Target0
{
    VsOut in_9 = { fragmentinput_fs_constellation_line.pos_9, fragmentinput_fs_constellation_line.dist_px_10, fragmentinput_fs_constellation_line.along_px_9, fragmentinput_fs_constellation_line.side_px_9, fragmentinput_fs_constellation_line.segment_len_px_9, fragmentinput_fs_constellation_line.polar_px_7, fragmentinput_fs_constellation_line.polar_limits_7, fragmentinput_fs_constellation_line.polar_sector_7 };
    const bool _e4 = polar_fragment_visible(in_9.polar_px, in_9.polar_limits, in_9.polar_sector);
    if (!(_e4)) {
        discard;
    }
    float _e10 = transform.style_params[0].y;
    float a_13 = clamp(_e10, 0.0, 1.0);
    float4 _e16 = style.color_premul;
    float _e22 = style.color_premul.w;
    const float4 _e25 = line_fragment_color(in_9, float4((_e16.xyz * a_13), (_e22 * a_13)));
    return _e25;
}

VertexOutput_vs_area vs_area(VsIn in_10, VsAreaBase base, uint vid_5 : SV_VertexID)
{
    AreaOut masked_1 = (AreaOut)0;
    AreaOut out_2 = (AreaOut)0;

    Transform tf_6 = transform;
    masked_1.pos = float4(2.0, 2.0, 0.0, 1.0);
    uint _e14 = style.primitive_flags;
    bool to_series_3 = ((_e14 & AREA_FILL_TO_SERIES) != 0u);
    const float2 _e19 = area_baseline();
    const bool _e26 = area_segment_drawn(tf_6, in_10.x_a, in_10.y_a, in_10.x_b, in_10.y_b, base.base_a, base.base_b, to_series_3, _e19);
    if (!(_e26)) {
        AreaOut _e28 = masked_1;
        const AreaOut areaout = _e28;
        const VertexOutput_vs_area areaout_1 = { areaout.polar_px, areaout.polar_limits, areaout.polar_sector, areaout.pos };
        return areaout_1;
    }
    const uint _e29 = line_step_mode();
    const StripSlot _e31 = strip_slot(vid_5, 4u);
    const AreaPiece _e39 = area_piece(in_10.x_a, in_10.y_a, in_10.x_b, in_10.y_b, base.base_a, base.base_b, to_series_3, _e19, _e29, _e31.piece);
    bool at_b_3 = (_e31.local >= 2u);
    bool on_base_1 = ((_e31.local & 1u) == 1u);
    const float2 _e50 = area_corner_ndc(tf_6, _e39, at_b_3, on_base_1, to_series_3);
    out_2.pos = float4(_e50, 0.0, 1.0);
    float4 _e56 = out_2.pos;
    const float2 _e58 = polar_clip_offset(tf_6, _e56.xy);
    out_2.polar_px = _e58;
    const float4 _e60 = polar_clip_limits(tf_6);
    out_2.polar_limits = _e60;
    const float4 _e62 = polar_clip_sector(tf_6);
    out_2.polar_sector = _e62;
    AreaOut _e63 = out_2;
    const AreaOut areaout_2 = _e63;
    const VertexOutput_vs_area areaout_2_ = { areaout_2.polar_px, areaout_2.polar_limits, areaout_2.polar_sector, areaout_2.pos };
    return areaout_2_;
}

float4 fs_area(FragmentInput_fs_area fragmentinput_fs_area) : SV_Target0
{
    AreaOut in_11 = { fragmentinput_fs_area.pos_11, fragmentinput_fs_area.polar_px_9, fragmentinput_fs_area.polar_limits_9, fragmentinput_fs_area.polar_sector_9 };
    const bool _e4 = polar_fragment_visible(in_11.polar_px, in_11.polar_limits, in_11.polar_sector);
    if (!(_e4)) {
        discard;
    }
    float4 _e8 = style.color_premul;
    return _e8;
}

VertexOutput_vs_sketch vs_sketch(VsIn in_12, VsArc arc_5, uint vid_6 : SV_VertexID)
{
    bool local_5 = (bool)0;
    VsOut masked_2 = (VsOut)0;
    float cap = 0.0;
    VsOut out_3 = (VsOut)0;

    Transform tf_7 = transform;
    const bool _e7 = sample_valid(tf_7, in_12.x_a, in_12.y_a);
    if (!(!(_e7))) {
        const bool _e14 = sample_valid(tf_7, in_12.x_b, in_12.y_b);
        local_5 = !(_e14);
    } else {
        local_5 = true;
    }
    bool _e17 = local_5;
    if (_e17) {
        masked_2.pos = float4(2.0, 2.0, 0.0, 1.0);
        VsOut _e25 = masked_2;
        const VsOut vsout_11 = _e25;
        const VertexOutput_vs_sketch vsout_11_ = { vsout_11.dist_px, vsout_11.along_px, vsout_11.side_px, vsout_11.segment_len_px, vsout_11.polar_px, vsout_11.polar_limits, vsout_11.polar_sector, vsout_11.pos };
        return vsout_11_;
    }
    const uint _e26 = line_step_mode();
    const StripSlot _e28 = strip_slot(vid_6, 18u);
    const StepPiece _e34 = step_piece(in_12.x_a, in_12.y_a, in_12.x_b, in_12.y_b, _e26, _e28.piece);
    const uint _e38 = step_piece_count(_e26);
    bool last_piece_1 = ((_e28.piece + 1u) == _e38);
    const float2 _e42 = data_to_ndc(tf_7, _e34.x0_, _e34.y0_);
    const float2 _e45 = data_to_ndc(tf_7, _e34.x1_, _e34.y1_);
    const float2 _e46 = step_piece_end(tf_7, _e34, _e42, _e45);
    float2 _e49 = transform.pixel_to_ndc;
    float2 a_px_1 = (_e42 / _e49);
    float2 _e53 = transform.pixel_to_ndc;
    const float2 _e55 = step_piece_end(tf_7, _e34, a_px_1, (_e46 / _e53));
    float2 delta_1 = (_e55 - a_px_1);
    float len_2 = length(delta_1);
    const float2 _e68 = step_piece_dir(tf_7, _e34, ((len_2 > 1e-6) ? (delta_1 / (max(len_2, 1e-6)).xx) : float2(0.0, 0.0)));
    float2 normal_px_1 = float2(-(_e68.y), _e68.x);
    float _e75 = style.line_width_px;
    float half_w_5 = (max(_e75, 1.0) * 0.5);
    uint _e83 = style.dash_len;
    float aa_extent_1 = ((_e83 > 0u) ? 0.0 : LINE_AA_EXTENT_PX);
    float geom_half_w_1 = (half_w_5 + aa_extent_1);
    uint k_5 = naga_div(_e28.local, 2u);
    bool on_pos_1 = ((_e28.local & 1u) == 1u);
    float t_28 = (float(k_5) / 8.0);
    float2 center_px_1 = lerp(a_px_1, _e55, t_28);
    float side_2 = (on_pos_1 ? 1.0 : -1.0);
    if ((k_5 == 0u)) {
        cap = -(geom_half_w_1);
    }
    if ((k_5 == SKETCH_SUBDIV)) {
        cap = geom_half_w_1;
    }
    const float _e112 = step_prefix_px(tf_7, in_12, _e26, _e28.piece);
    const float _e116 = arc_delta(arc_5.arc_b, arc_5.arc_a);
    float arc_end_1 = (last_piece_1 ? _e116 : (_e112 + len_2));
    float offset_at = lerp(_e112, arc_end_1, t_28);
    float _e123 = transform.style_params[0].z;
    uint _e127 = style.series_salt;
    uint seed_7 = (naga_f2u32(_e123) ^ _e127);
    float _e134 = transform.style_params[0].x;
    float _e139 = transform.style_params[0].y;
    const float _e140 = sketch_line_offset_from(arc_5.arc_a, offset_at, _e134, _e139, seed_7);
    float4 _e144[2] = style.dash;
    uint _e147 = style.dash_len;
    const float _e148 = dash_period(_e144, _e147);
    const float _e149 = arc_dash_phase(arc_5.arc_a, _e148);
    float arc_at = (_e149 + offset_at);
    float _e151 = cap;
    float2 corner_px_1 = ((center_px_1 + (_e68 * _e151)) + (normal_px_1 * ((geom_half_w_1 * side_2) + _e140)));
    float2 _e160 = transform.pixel_to_ndc;
    float2 corner_ndc_1 = (corner_px_1 * _e160);
    out_3.pos = float4(corner_ndc_1, 0.0, 1.0);
    float4 _e169 = out_3.pos;
    const float2 _e171 = polar_clip_offset(tf_7, _e169.xy);
    out_3.polar_px = _e171;
    const float4 _e173 = polar_clip_limits(tf_7);
    out_3.polar_limits = _e173;
    const float4 _e175 = polar_clip_sector(tf_7);
    out_3.polar_sector = _e175;
    float _e177 = cap;
    uint _e180 = style.dash_len;
    out_3.dist_px = (arc_at + ((_e180 == 0u) ? _e177 : 0.0));
    uint _e188 = style.dash_len;
    if ((_e188 > 0u)) {
        out_3.dist_px = ((arc_at + ((k_5 == 0u) ? -(half_w_5) : 0.0)) + ((k_5 == SKETCH_SUBDIV) ? half_w_5 : 0.0));
    }
    float _e205 = cap;
    out_3.along_px = ((t_28 * len_2) + _e205);
    out_3.side_px = (geom_half_w_1 * side_2);
    out_3.segment_len_px = len_2;
    VsOut _e210 = out_3;
    const VsOut vsout_12 = _e210;
    const VertexOutput_vs_sketch vsout_12_ = { vsout_12.dist_px, vsout_12.along_px, vsout_12.side_px, vsout_12.segment_len_px, vsout_12.polar_px, vsout_12.polar_limits, vsout_12.polar_sector, vsout_12.pos };
    return vsout_12_;
}

VertexOutput_vs_ribbon vs_ribbon(VsIn in_13, VsArc arc_6, uint vid_7 : SV_VertexID)
{
    bool local_6 = (bool)0;
    RibbonOut masked_3 = (RibbonOut)0;
    float cap_1 = 0.0;
    RibbonOut out_4 = (RibbonOut)0;

    Transform tf_8 = transform;
    const bool _e7 = sample_valid(tf_8, in_13.x_a, in_13.y_a);
    if (!(!(_e7))) {
        const bool _e14 = sample_valid(tf_8, in_13.x_b, in_13.y_b);
        local_6 = !(_e14);
    } else {
        local_6 = true;
    }
    bool _e17 = local_6;
    if (_e17) {
        masked_3.pos = float4(2.0, 2.0, 0.0, 1.0);
        RibbonOut _e25 = masked_3;
        const RibbonOut ribbonout = _e25;
        const VertexOutput_vs_ribbon ribbonout_1 = { ribbonout.cross_d, ribbonout.center_i, ribbonout.cap_d, ribbonout.polar_px, ribbonout.polar_limits, ribbonout.polar_sector, ribbonout.pos };
        return ribbonout_1;
    }
    const uint _e26 = line_step_mode();
    const StripSlot _e28 = strip_slot(vid_7, 18u);
    const StepPiece _e34 = step_piece(in_13.x_a, in_13.y_a, in_13.x_b, in_13.y_b, _e26, _e28.piece);
    const uint _e38 = step_piece_count(_e26);
    bool last_piece_2 = ((_e28.piece + 1u) == _e38);
    const float2 _e42 = data_to_px(tf_8, _e34.x0_, _e34.y0_);
    const float2 _e45 = data_to_px(tf_8, _e34.x1_, _e34.y1_);
    const float2 _e46 = step_piece_end(tf_8, _e34, _e42, _e45);
    float2 delta_2 = (_e46 - _e42);
    float len_3 = length(delta_2);
    const float2 _e59 = step_piece_dir(tf_8, _e34, ((len_3 > 1e-6) ? (delta_2 / (max(len_3, 1e-6)).xx) : float2(0.0, 0.0)));
    float2 normal_px_2 = float2(-(_e59.y), _e59.x);
    float _e68 = transform.style_params[0].y;
    float half_geom = max(_e68, 1.0);
    uint k_6 = naga_div(_e28.local, 2u);
    float t_29 = (float(k_6) / 8.0);
    float side_3 = (((_e28.local & 1u) == 1u) ? 1.0 : -1.0);
    if ((k_6 == 0u)) {
        cap_1 = -(half_geom);
    }
    if ((k_6 == CONS_RIBBON_SUBDIV)) {
        cap_1 = half_geom;
    }
    float _e93 = cap_1;
    float2 center_px_2 = (lerp(_e42, _e46, t_29) + (_e59 * _e93));
    float2 corner_px_2 = (center_px_2 + ((normal_px_2 * half_geom) * side_3));
    float _e103 = transform.style_params[0].w;
    uint _e107 = style.series_salt;
    uint seed_8 = (naga_f2u32(_e103) ^ _e107);
    float _e113 = transform.style_params[0].z;
    float intensity_cfg = max(_e113, 0.0);
    const float _e117 = step_prefix_px(tf_8, in_13, _e26, _e28.piece);
    const float _e121 = arc_delta(arc_6.arc_b, arc_6.arc_a);
    float arc_end_2 = (last_piece_2 ? _e121 : (_e117 + len_3));
    float offset_px_4 = lerp(_e117, arc_end_2, t_29);
    float2 _e128 = transform.pixel_to_ndc;
    out_4.pos = float4((corner_px_2 * _e128), 0.0, 1.0);
    float4 _e135 = out_4.pos;
    const float2 _e137 = polar_clip_offset(tf_8, _e135.xy);
    out_4.polar_px = _e137;
    const float4 _e139 = polar_clip_limits(tf_8);
    out_4.polar_limits = _e139;
    const float4 _e141 = polar_clip_sector(tf_8);
    out_4.polar_sector = _e141;
    out_4.cross_d = side_3;
    const float _e145 = cons_clump(arc_6.arc_a, offset_px_4, seed_8);
    out_4.center_i = (intensity_cfg * _e145);
    float _e148 = cap_1;
    out_4.cap_d = (abs(_e148) / max(half_geom, 1e-6));
    RibbonOut _e153 = out_4;
    const RibbonOut ribbonout_2 = _e153;
    const VertexOutput_vs_ribbon ribbonout_2_ = { ribbonout_2.cross_d, ribbonout_2.center_i, ribbonout_2.cap_d, ribbonout_2.polar_px, ribbonout_2.polar_limits, ribbonout_2.polar_sector, ribbonout_2.pos };
    return ribbonout_2_;
}

float4 fs_ribbon(FragmentInput_fs_ribbon fragmentinput_fs_ribbon) : SV_Target0
{
    RibbonOut in_14 = { fragmentinput_fs_ribbon.pos_14, fragmentinput_fs_ribbon.cross_d_1, fragmentinput_fs_ribbon.center_i_1, fragmentinput_fs_ribbon.cap_d_1, fragmentinput_fs_ribbon.polar_px_12, fragmentinput_fs_ribbon.polar_limits_12, fragmentinput_fs_ribbon.polar_sector_12 };
    const bool _e4 = polar_fragment_visible(in_14.polar_px, in_14.polar_limits, in_14.polar_sector);
    if (!(_e4)) {
        discard;
    }
    float gauss = exp((-2.77 * ((in_14.cross_d * in_14.cross_d) + (in_14.cap_d * in_14.cap_d))));
    float i_9 = (in_14.center_i * gauss);
    float4 _e20 = style.color_premul;
    return float4((_e20.xyz * i_9), i_9);
}

VertexOutput_vs_stars vs_stars(uint vid_8 : SV_VertexID, uint slot : SV_InstanceID)
{
    bool local_7 = (bool)0;
    StarOut dropped = (StarOut)0;
    bool alive = (bool)0;
    bool local_8 = (bool)0;
    StarOut masked_4 = (StarOut)0;
    StepPiece piece_1 = (StepPiece)0;
    float t_piece = (float)0;
    float arc_in = (float)0;
    uint k = 0u;
    bool local_9 = (bool)0;
    float b = (float)0;
    float2 center_ = (float2)0;
    float2 c_1 = (float2)0;
    StarOut out_5 = (StarOut)0;

    Transform tf_9 = transform;
    uint corner = naga_mod(vid_8, 6u);
    float _e10 = transform.style_params[0].x;
    float density = max(_e10, 0.0);
    float _e17 = transform.style_params[0].w;
    uint _e21 = style.series_salt;
    uint seed_9 = (naga_f2u32(_e17) ^ _e21);
    float _e27 = transform.style_params[1].x;
    float star_scale = max(_e27, 0.0);
    float _e34 = transform.style_params[1].y;
    float spread = max(_e34, 0.0);
    float _e41 = transform.style_params[2].y;
    float star_brightness = clamp(_e41, 0.0, 8.0);
    const float _e45 = cons_star_pitch();
    uint n_5 = star_vsp.n_points;
    uint2 total_1 = asuint(star_arc.Load2((n_5 - 1u)*8));
    const float _e55 = cons_h(slot, 2839u, seed_9);
    if ((_e55 < 0.22)) {
        local_7 = (slot > 0u);
    } else {
        local_7 = false;
    }
    bool is_companion = local_7;
    uint primary_id = (is_companion ? (slot - 1u) : slot);
    const float _e68 = cons_h(primary_id, 1793u, seed_9);
    const uint2 _e75 = arc_slot_position(primary_id, (0.5 + (0.8 * (_e68 - 0.5))), _e45);
    float p_exist = clamp(((density * _e45) / 100.0), 0.0, 1.0);
    const float _e83 = cons_h(slot, 3605u, seed_9);
    if (!((_e83 < p_exist))) {
        dropped.pos = float4(2.0, 2.0, 0.0, 1.0);
        StarOut _e93 = dropped;
        const StarOut starout = _e93;
        const VertexOutput_vs_stars starout_1 = { starout.uv, starout.tint, starout.brightness, starout.polar_px, starout.polar_limits, starout.polar_sector, starout.pos };
        return starout_1;
    }
    const bool _e94 = arc_less(_e75, total_1);
    alive = _e94;
    const uint _e96 = arc_walk_segment(n_5, _e75);
    uint2 seg_a = asuint(star_arc.Load2(_e96*8));
    uint2 _e104 = asuint(star_arc.Load2((_e96 + 1u)*8));
    const float _e105 = arc_delta(_e104, seg_a);
    const float _e106 = arc_delta(_e75, seg_a);
    if ((_e105 <= 0.0)) {
        alive = false;
    }
    float t_30 = clamp((_e106 / max(_e105, 1e-6)), 0.0, 1.0);
    uint _e118 = star_vsp.x_base;
    const float2 _e119 = star_pool_pair(_e118, _e96);
    uint _e122 = star_vsp.y_base;
    const float2 _e123 = star_pool_pair(_e122, _e96);
    const bool _e124 = sample_valid(tf_9, _e119, _e123);
    if (!(!(_e124))) {
        uint _e131 = star_vsp.x_base;
        const float2 _e134 = star_pool_pair(_e131, (_e96 + 1u));
        uint _e137 = star_vsp.y_base;
        const float2 _e140 = star_pool_pair(_e137, (_e96 + 1u));
        const bool _e141 = sample_valid(tf_9, _e134, _e140);
        local_8 = !(_e141);
    } else {
        local_8 = true;
    }
    bool _e144 = local_8;
    if (_e144) {
        masked_4.pos = float4(2.0, 2.0, 0.0, 1.0);
        StarOut _e152 = masked_4;
        const StarOut starout_2 = _e152;
        const VertexOutput_vs_stars starout_2_ = { starout_2.uv, starout_2.tint, starout_2.brightness, starout_2.polar_px, starout_2.polar_limits, starout_2.polar_sector, starout_2.pos };
        return starout_2_;
    }
    uint _e155 = star_vsp.x_base;
    const float2 _e156 = star_pool_pair(_e155, _e96);
    uint _e159 = star_vsp.y_base;
    const float2 _e160 = star_pool_pair(_e159, _e96);
    uint _e163 = star_vsp.x_base;
    const float2 _e166 = star_pool_pair(_e163, (_e96 + 1u));
    uint _e169 = star_vsp.y_base;
    const float2 _e172 = star_pool_pair(_e169, (_e96 + 1u));
    uint _e175 = star_vsp.mode;
    const StepPiece _e177 = step_piece(_e156, _e160, _e166, _e172, _e175, 0u);
    piece_1 = _e177;
    t_piece = t_30;
    uint _e182 = star_vsp.mode;
    const uint _e183 = step_piece_count(_e182);
    if ((_e183 > 1u)) {
        arc_in = _e106;
        uint2 loop_bound_8 = uint2(4294967295u, 4294967295u);
        while(true) {
            if (all(loop_bound_8 == uint2(0u, 0u))) { break; }
            loop_bound_8 -= uint2(loop_bound_8.y == 0u, 1u);
            uint _e191 = star_vsp.mode;
            uint _e192 = k;
            const StepPiece _e193 = step_piece(_e156, _e160, _e166, _e172, _e191, _e192);
            piece_1 = _e193;
            StepPiece _e194 = piece_1;
            const float _e195 = step_piece_len_px(tf_9, _e194);
            uint _e196 = k;
            if (!(((_e196 + 1u) >= _e183))) {
                float _e203 = arc_in;
                local_9 = (_e203 <= _e195);
            } else {
                local_9 = true;
            }
            bool _e206 = local_9;
            if (_e206) {
                float _e207 = arc_in;
                t_piece = clamp((_e207 / max(_e195, 1e-6)), 0.0, 1.0);
                break;
            }
            float _e214 = arc_in;
            arc_in = (_e214 - _e195);
            uint _e216 = k;
            k = (_e216 + 1u);
        }
    }
    float2 _e220 = piece_1.x0_;
    float2 _e222 = piece_1.y0_;
    const float2 _e223 = data_to_px(tf_9, _e220, _e222);
    StepPiece _e224 = piece_1;
    float2 _e226 = piece_1.x1_;
    float2 _e228 = piece_1.y1_;
    const float2 _e229 = data_to_px(tf_9, _e226, _e228);
    const float2 _e230 = step_piece_end(tf_9, _e224, _e223, _e229);
    float2 delta_3 = (_e230 - _e223);
    float len_4 = length(delta_3);
    StepPiece _e233 = piece_1;
    const float2 _e244 = step_piece_dir(tf_9, _e233, ((len_4 > 1e-6) ? (delta_3 / (max(len_4, 1e-6)).xx) : float2(0.0, 0.0)));
    float2 normal_px_3 = float2(-(_e244.y), _e244.x);
    if (!((len_4 > 1e-6))) {
        alive = false;
    }
    const float _e254 = cons_h(primary_id, 4081u, seed_9);
    const float _e256 = cons_h(primary_id, 4082u, seed_9);
    float off = ((((_e254 + _e256) - 1.0) * spread) * 1.7);
    float _e267 = transform.style_params[1].z;
    float faint_bias = clamp(_e267, 0.5, 24.0);
    const float _e272 = cons_h(primary_id, 34473u, seed_9);
    b = (0.12 + (0.88 * pow(_e272, faint_bias)));
    if (is_companion) {
        float _e279 = b;
        b = (_e279 * 0.35);
    }
    const float _e283 = cons_pop(_e75, 0.0, seed_9);
    float pop = clamp(_e283, 0.0, 1.0);
    const float _e288 = cons_h(primary_id, 32327u, seed_9);
    float t_norm = lerp(lerp(0.04, 0.3, _e288), lerp(0.45, 0.95, _e288), pop);
    float4 _e306 = cons_lut_tex.Load(int3(int2(naga_f2i32((clamp(t_norm, 0.0, 1.0) * 255.0)), int(0)), int(0)));
    float3 tint_2 = _e306.xyz;
    float _e308 = b;
    float r_star = (star_scale * (0.9 + (3.4 * pow(_e308, 0.7))));
    float quad_half = (r_star * 4.0);
    float _e318 = t_piece;
    center_ = (lerp(_e223, _e230, _e318) + (normal_px_3 * off));
    if (is_companion) {
        const float _e324 = cons_h(slot, 2630u, seed_9);
        float ang = (_e324 * 6.2831855);
        const float _e328 = cons_h(slot, 3349u, seed_9);
        const float _e333 = cons_structure_scale();
        float sep = ((2.0 + (2.0 * _e328)) * _e333);
        float2 _e335 = center_;
        center_ = (_e335 + (float2(cos(ang), sin(ang)) * sep));
    }
    switch(corner) {
        case 0u:
        case 3u: {
            c_1 = float2(-1.0, -1.0);
            break;
        }
        case 1u: {
            c_1 = float2(1.0, -1.0);
            break;
        }
        case 2u:
        case 4u: {
            c_1 = float2(1.0, 1.0);
            break;
        }
        default: {
            c_1 = float2(-1.0, 1.0);
            break;
        }
    }
    bool _e354 = alive;
    float q_2 = (quad_half * (_e354 ? 1.0 : 0.0));
    float2 _e359 = center_;
    float2 _e360 = c_1;
    float2 corner_px_3 = (_e359 + (_e360 * q_2));
    float2 _e367 = transform.pixel_to_ndc;
    out_5.pos = float4((corner_px_3 * _e367), 0.0, 1.0);
    float4 _e374 = out_5.pos;
    const float2 _e376 = polar_clip_offset(tf_9, _e374.xy);
    out_5.polar_px = _e376;
    const float4 _e378 = polar_clip_limits(tf_9);
    out_5.polar_limits = _e378;
    const float4 _e380 = polar_clip_sector(tf_9);
    out_5.polar_sector = _e380;
    float2 _e382 = c_1;
    out_5.uv = ((_e382 * 0.5) + float2(0.5, 0.5));
    out_5.tint = tint_2;
    float _e391 = b;
    out_5.brightness = (_e391 * star_brightness);
    StarOut _e393 = out_5;
    const StarOut starout_3 = _e393;
    const VertexOutput_vs_stars starout_3_ = { starout_3.uv, starout_3.tint, starout_3.brightness, starout_3.polar_px, starout_3.polar_limits, starout_3.polar_sector, starout_3.pos };
    return starout_3_;
}

float4 fs_stars(FragmentInput_fs_stars fragmentinput_fs_stars) : SV_Target0
{
    StarOut in_15 = { fragmentinput_fs_stars.pos_16, fragmentinput_fs_stars.uv_1, fragmentinput_fs_stars.tint_1, fragmentinput_fs_stars.brightness_1, fragmentinput_fs_stars.polar_px_14, fragmentinput_fs_stars.polar_limits_14, fragmentinput_fs_stars.polar_sector_14 };
    const bool _e4 = polar_fragment_visible(in_15.polar_px, in_15.polar_limits, in_15.polar_sector);
    if (!(_e4)) {
        discard;
    }
    float4 s = cons_psf_tex.SampleLevel(cons_samp, in_15.uv, 0.0);
    float3 col = ((((1.0).xxx * s.x) + (in_15.tint * s.y)) * in_15.brightness);
    float a_14 = max(col.x, max(col.y, col.z));
    return float4(col, a_14);
}

VertexOutput_vs_parallel vs_parallel(uint vid_9 : SV_VertexID, uint inst_1 : SV_InstanceID)
{
    const VsOut _e2 = parallel_stroke(inst_1, vid_9);
    const uint2 _e3 = parallel_segment(inst_1);
    const float4 _e5 = parallel_row_color(_e3.x);
    const ParallelVsOut _e6 = parallel_out(_e2, _e5);
    const ParallelVsOut parallelvsout_1 = _e6;
    const VertexOutput_vs_parallel parallelvsout_1_ = { parallelvsout_1.dist_px, parallelvsout_1.along_px, parallelvsout_1.side_px, parallelvsout_1.segment_len_px, parallelvsout_1.polar_px, parallelvsout_1.polar_limits, parallelvsout_1.polar_sector, parallelvsout_1.color_premul, parallelvsout_1.pos };
    return parallelvsout_1_;
}

VertexOutput_vs_parallel_selected vs_parallel_selected(uint vid_10 : SV_VertexID, uint inst_2 : SV_InstanceID)
{
    const VsOut _e2 = parallel_stroke(inst_2, vid_10);
    float4 _e5 = style.color_premul;
    const ParallelVsOut _e6 = parallel_out(_e2, _e5);
    const ParallelVsOut parallelvsout_2 = _e6;
    const VertexOutput_vs_parallel_selected parallelvsout_2_ = { parallelvsout_2.dist_px, parallelvsout_2.along_px, parallelvsout_2.side_px, parallelvsout_2.segment_len_px, parallelvsout_2.polar_px, parallelvsout_2.polar_limits, parallelvsout_2.polar_sector, parallelvsout_2.color_premul, parallelvsout_2.pos };
    return parallelvsout_2_;
}

float4 fs_parallel(FragmentInput_fs_parallel fragmentinput_fs_parallel) : SV_Target0
{
    ParallelVsOut in_16 = { fragmentinput_fs_parallel.pos_19, fragmentinput_fs_parallel.dist_px_14, fragmentinput_fs_parallel.along_px_13, fragmentinput_fs_parallel.side_px_13, fragmentinput_fs_parallel.segment_len_px_13, fragmentinput_fs_parallel.polar_px_17, fragmentinput_fs_parallel.polar_limits_17, fragmentinput_fs_parallel.polar_sector_17, fragmentinput_fs_parallel.color_premul_2 };
    VsOut stroke_1 = (VsOut)0;

    const bool _e4 = polar_fragment_visible(in_16.polar_px, in_16.polar_limits, in_16.polar_sector);
    if (!(_e4)) {
        discard;
    }
    stroke_1.pos = in_16.pos;
    stroke_1.dist_px = in_16.dist_px;
    stroke_1.along_px = in_16.along_px;
    stroke_1.side_px = in_16.side_px;
    stroke_1.segment_len_px = in_16.segment_len_px;
    stroke_1.polar_px = in_16.polar_px;
    stroke_1.polar_limits = in_16.polar_limits;
    stroke_1.polar_sector = in_16.polar_sector;
    VsOut _e23 = stroke_1;
    const float4 _e25 = line_fragment_color(_e23, in_16.color_premul);
    return _e25;
}

[numthreads(64, 1, 1)]
void pick_parallel(uint local_index : SV_GroupIndex, uint3 workgroup_id : SV_GroupID, uint3 groups : SV_GroupID)
{
    if (local_index == 0) {
        parallel_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index);
    uint group = (workgroup_id.x + (workgroup_id.y * groups.x));
    uint index_5 = ((group * PARALLEL_PICK_WORKGROUP_SIZE) + local_index);
    const DataPickCandidate _e11 = parallel_pick_invalid();
    best = _e11;
    uint _e15 = parallel_params.axes;
    uint segments_1 = (max(_e15, 2u) - 1u);
    uint _e22 = parallel_params.rows;
    uint count_2 = (_e22 * segments_1);
    if ((index_5 < count_2)) {
        const DataPickCandidate _e25 = parallel_pick_candidate(index_5);
        DataPickCandidate _e26 = best;
        const bool _e27 = parallel_pick_better(_e25, _e26);
        if (_e27) {
            best = _e25;
        }
    }
    DataPickCandidate _e28 = best;
    const DataPickCandidate _e29 = parallel_pick_fold(local_index, _e28);
    if ((local_index == 0u)) {
        {
            DataPickCandidate _value3 = _e29;
            data_pick_partials.Store(group*32+0, asuint(_value3.valid));
            data_pick_partials.Store(group*32+4, asuint(_value3.paint_order));
            data_pick_partials.Store(group*32+8, asuint(_value3.kind));
            data_pick_partials.Store(group*32+12, asuint(_value3.index0_));
            data_pick_partials.Store(group*32+16, asuint(_value3.index1_));
            data_pick_partials.Store(group*32+20, asuint(_value3.index2_));
            data_pick_partials.Store(group*32+24, asuint(_value3.distance_px));
            data_pick_partials.Store(group*32+28, asuint(_value3.primitive_order));
        }
        return;
    } else {
        return;
    }
}

uint NagaBufferLengthRW(RWByteAddressBuffer buffer)
{
    uint ret;
    buffer.GetDimensions(ret);
    return ret;
}

[numthreads(64, 1, 1)]
void pick_reduce_parallel(uint local_index_1 : SV_GroupIndex)
{
    if (local_index_1 == 0) {
        parallel_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_1 = (DataPickCandidate)0;
    uint index = (uint)0;

    figgy_zero_workgroup(local_index_1);
    const DataPickCandidate _e1 = parallel_pick_invalid();
    best_1 = _e1;
    uint count_3 = ((NagaBufferLengthRW(data_pick_partials) - 0) / 32);
    index = local_index_1;
    uint2 loop_bound_9 = uint2(4294967295u, 4294967295u);
    while(true) {
        if (all(loop_bound_9 == uint2(0u, 0u))) { break; }
        loop_bound_9 -= uint2(loop_bound_9.y == 0u, 1u);
        uint _e6 = index;
        if ((_e6 < count_3)) {
        } else {
            break;
        }
        {
            uint _e9 = index;
            DataPickCandidate candidate_2 = ConstructDataPickCandidate(asuint(data_pick_partials.Load(_e9*32+0)), asuint(data_pick_partials.Load(_e9*32+4)), asuint(data_pick_partials.Load(_e9*32+8)), asuint(data_pick_partials.Load(_e9*32+12)), asuint(data_pick_partials.Load(_e9*32+16)), asuint(data_pick_partials.Load(_e9*32+20)), asfloat(data_pick_partials.Load(_e9*32+24)), asuint(data_pick_partials.Load(_e9*32+28)));
            DataPickCandidate _e12 = best_1;
            const bool _e13 = parallel_pick_better(candidate_2, _e12);
            if (_e13) {
                best_1 = candidate_2;
            }
            uint _e14 = index;
            index = (_e14 + PARALLEL_PICK_WORKGROUP_SIZE);
        }
    }
    DataPickCandidate _e17 = best_1;
    const DataPickCandidate _e18 = parallel_pick_fold(local_index_1, _e17);
    if ((local_index_1 == 0u)) {
        {
            DataPickCandidate _value3 = _e18;
            data_pick_output.Store(0, asuint(_value3.valid));
            data_pick_output.Store(4, asuint(_value3.paint_order));
            data_pick_output.Store(8, asuint(_value3.kind));
            data_pick_output.Store(12, asuint(_value3.index0_));
            data_pick_output.Store(16, asuint(_value3.index1_));
            data_pick_output.Store(20, asuint(_value3.index2_));
            data_pick_output.Store(24, asuint(_value3.distance_px));
            data_pick_output.Store(28, asuint(_value3.primitive_order));
        }
        return;
    } else {
        return;
    }
}
