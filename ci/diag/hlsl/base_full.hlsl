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
    float4 k0_;
    float4 k1_;
    float4 k2_;
    float2 count_scale;
    int _end_pad_0;
    int _end_pad_1;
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

struct Material {
    float4 params;
    float4 finish;
};

struct Bar {
    float4 rect;
    float4 radii;
    float4 color;
    Material material;
    float4 outline;
    float4 outline_color;
    float4 effects;
};

struct Sector {
    float4 geometry;
    float4 arc;
    float4 color;
    Material material;
    float4 detail;
    float4 rounding;
    float4 outline;
    float4 outline_color;
    float4 effects;
    float4 light;
};

struct CategoryBarParams {
    uint positions;
    uint count;
    uint member;
    uint members;
    uint mode;
    uint horizontal;
    float gap_px;
    float group_width;
    float corner_radius_px;
    float emphasis;
    float scale;
    uint seed;
    float2 slot_half;
    uint wedge;
    uint _reserved;
};

struct CategoryStack {
    float2 positive;
    float2 negative;
};

struct CategoryBar {
    bool valid;
    int _pad1_0;
    int _pad1_1;
    int _pad1_2;
    float4 rect;
    float4 radii;
    uint edges;
    float end_px;
    bool exposed;
    int _pad6_0;
    float4 wedge;
    float4 arc;
};

struct ResolvedBarStyle {
    float4 fill_color_premul;
    float4 border_color_premul;
    float border_width_px;
    float gap_px;
    float width_ratio;
    int _pad5_0;
    float4 material;
    float4 finish;
};

struct CategoryVsOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float4 rect : LOC1;
    nointerpolation float4 radii : LOC2;
    nointerpolation float4 fill : LOC3;
    nointerpolation float4 outline_color : LOC4;
    nointerpolation float4 material : LOC5;
    nointerpolation float4 metrics : LOC6;
    nointerpolation float4 wedge : LOC7;
    nointerpolation float4 arc : LOC8;
};

struct BarStyleMapMeta {
    uint style_count;
    uint override_count;
    uint has_index;
    uint _pad;
};

struct BarStyleOverride {
    uint bin_index;
    uint _pad0_;
    uint _pad1_;
    uint _pad2_;
    float4 fill_color_premul;
    float4 border_color_premul;
    float4 params;
    float4 material;
    float4 finish;
};

struct BarStyleSlot {
    float4 fill_color_premul;
    float4 border_color_premul;
    float4 params;
    float4 material;
    float4 finish;
};

struct DataPoint {
    float2 x;
    float2 y;
};

struct ErrorBarSegment {
    DataPoint a;
    DataPoint b;
    float2 a_px;
    float2 b_px;
    float2 perp;
    float half_stroke;
    int _end_pad_0;
};

struct ErrorBarCorner {
    bool at_a;
    float side;
};

struct BoxValue {
    float2 pair;
    bool ok;
    int _end_pad_0;
};

struct BoxStats {
    bool valid;
    int _pad1_0;
    float2 q_low;
    float2 q_high;
    float2 median;
    float2 low;
    float2 high;
    float2 mean;
    bool has_mean;
    int _pad8_0;
    float2 ci_low;
    float2 ci_high;
    bool has_ci;
    int _pad11_0;
    float2 position;
};

struct BoxLayout {
    bool valid;
    float cross0_;
    float cross1_;
    float middle;
    float offset;
    float thickness;
};

struct BoxBody {
    bool valid;
    int _pad1_0;
    int _pad1_1;
    int _pad1_2;
    float4 rect;
    float4 radii;
    float4 notch;
    float4 quad;
};

struct BoxStroke {
    bool enabled;
    int _pad1_0;
    ErrorBarSegment segment;
};

struct BoxMarker {
    bool valid;
    int _pad1_0;
    float2 centre;
    float radius;
    uint shape;
    bool filled;
    int _end_pad_0;
};

struct BoxVsOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float4 rect : LOC1;
    nointerpolation float4 radii : LOC2;
    nointerpolation float4 fill : LOC3;
    nointerpolation float4 outline_color : LOC4;
    nointerpolation float4 material : LOC5;
    nointerpolation float4 metrics : LOC6;
    nointerpolation float4 notch : LOC7;
    nointerpolation uint draws : LOC8;
};

struct RangeBar {
    bool valid;
    int _pad1_0;
    float2 position;
    float2 start;
    float2 end;
    BoxLayout place;
    float start_px;
    float end_px;
    float4 rect;
    float4 radii;
};

struct RangeSplit {
    bool ok;
    float along;
};

struct RangeRect {
    bool ok;
    int _pad1_0;
    int _pad1_1;
    int _pad1_2;
    float4 rect;
};

struct RangeVsOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float4 rect : LOC1;
    nointerpolation float4 radii : LOC2;
    nointerpolation float4 fill : LOC3;
    nointerpolation float4 outline_color : LOC4;
    nointerpolation float4 material : LOC5;
    nointerpolation float4 metrics : LOC6;
    nointerpolation float4 progress : LOC7;
    nointerpolation uint draws : LOC8;
};

struct RangeLinkRoute {
    bool valid;
    int _pad1_0;
    float2 exit;
    float2 corner;
    float2 tip;
    float2 dir;
    float2 down;
    float radius;
    float span;
};

struct RangeLinkVsOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float2 link : LOC1;
    nointerpolation float4 color : LOC2;
};

struct ViolinPoint {
    bool ok;
    float along;
    float width;
};

struct ViolinSegment {
    bool valid;
    uint group;
    BoxLayout place;
    ViolinPoint a;
    ViolinPoint b;
    ViolinPoint prev;
    ViolinPoint next;
};

struct ViolinVsOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float4 segment : LOC1;
    nointerpolation float4 neighbours : LOC2;
    nointerpolation float4 frame : LOC3;
    nointerpolation float4 fill : LOC4;
    nointerpolation float4 outline_color : LOC5;
    nointerpolation float4 metrics : LOC6;
};

struct BoxRawPoint {
    bool valid;
    int _pad1_0;
    float2 centre;
    float radius;
    uint shape;
    bool filled;
    int _end_pad_0;
};

struct BoxPointVsOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float4 marker : LOC1;
    nointerpolation float4 fill : LOC2;
    nointerpolation float4 metrics : LOC3;
};

struct VsIn {
    uint vi : SV_VertexID;
    float2 edge_lo : LOC0;
    float2 edge_hi : LOC1;
    float2 value : LOC2;
};

struct VsOut {
    float4 pos : SV_Position;
    nointerpolation float4 color_premul : LOC0;
};

struct EnvelopeParams {
    uint edges;
    uint values;
    uint count;
    uint pixels;
};

struct _atomic_compare_exchange_result_Uint_4_ {
    uint old_value;
    bool exchanged;
};

struct EnvelopeVertex {
    float4 pos : SV_Position;
    nointerpolation float4 fill : LOC0;
};

struct ContourLabelFrame {
    float2 centre;
    float2 right;
    float2 up;
};

struct LabelParams {
    float atlas_w;
    float atlas_h;
    float cell_stride_w;
    float cell_stride_h;
    uint columns;
    uint rows;
    float gutter;
    uint level_count;
};

struct LabelOut {
    float4 pos : SV_Position;
    float2 uv : LOC0;
};

struct ValueLabelParams {
    LabelParams atlas;
    uint4 shape;
    float4 metrics;
    float4 selection_color;
    float4 selection;
    float4 radar;
    float4 ring;
    float4 ink_dark;
    float4 ink_light;
    float4 ink_back;
    float4 ink_base;
};

struct ValueLabelBox {
    bool valid;
    int _pad1_0;
    int _pad1_1;
    int _pad1_2;
    float4 rect;
};

struct RadarSpoke {
    float2 inner;
    float2 u;
    float2 n;
};

struct RadarSpokeLabel {
    bool valid;
    uint member;
    float t;
    int _pad3_0;
    float2 vertex;
    float2 size;
    float clear;
    int _end_pad_0;
};

struct ValueLabelOut {
    float4 pos : SV_Position;
    float2 uv : LOC0;
    float2 local : LOC1;
    nointerpolation float4 under : LOC2;
    nointerpolation float4 split : LOC3;
    nointerpolation float4 bar : LOC4;
};

struct ValueLabelSelectionOut {
    float4 pos : SV_Position;
    float2 local : LOC0;
    nointerpolation float4 rect : LOC1;
};

static const float PROB_FLOOR = 1e-30;
static const uint MATERIAL_FLAT = 0u;
static const uint MATERIAL_MATTE = 1u;
static const uint MATERIAL_CERAMIC = 2u;
static const uint MATERIAL_BRUSHED_METAL = 3u;
static const uint MATERIAL_PAPER = 4u;
static const uint MATERIAL_WOOD = 5u;
static const uint MATERIAL_SATIN_METAL = 6u;
static const uint MATERIAL_TOON = 7u;
static const uint MATERIAL_ENAMEL = 8u;
static const uint MATERIAL_HATCH = 9u;
static const uint MATERIAL_PEARL = 10u;
static const float BAR_UNIT_PX = 150.0;
static const float3 BAR_LIGHT = float3(-0.5, -0.6, 1.0);
static const float TAU = 6.2831855;
static const uint CATEGORY_BAR_MODE_GROUPED = 0u;
static const uint CATEGORY_BAR_MODE_STACKED = 1u;
static const uint CATEGORY_BAR_MODE_PERCENT = 2u;
static const uint CATEGORY_BAR_VERTICES = 6u;
static const uint CATEGORY_EDGE_LEFT = 1u;
static const uint CATEGORY_EDGE_RIGHT = 2u;
static const uint CATEGORY_EDGE_TOP = 4u;
static const uint CATEGORY_EDGE_BOTTOM = 8u;
static const uint BAR_STYLE_MASK_FILL = 1u;
static const uint BAR_STYLE_MASK_BORDER_COLOR = 2u;
static const uint BAR_STYLE_MASK_BORDER_WIDTH = 4u;
static const uint BAR_STYLE_MASK_GAP = 8u;
static const uint BAR_STYLE_MASK_WIDTH_RATIO = 16u;
static const uint BAR_STYLE_MASK_MATERIAL = 32u;
static const float CATEGORY_BAR_ROUGHNESS = 0.35;
static const uint DATA_PICK_KIND_HISTOGRAM_BIN = 1u;
static const uint DATA_PICK_WORKGROUP_SIZE = 64u;
static const uint DATA_PICK_ENVELOPE = 1u;
static const float QUAD_MARGIN_PX = 2.0;
static const float STROKE_HALF_PX = 0.75;
static const float MARKER_PI = 3.1415927;
static const float MARKER_HALF_PI = 1.5707964;
static const float STAR_INNER_RATIO = 0.5;
static const float SKETCH_TAU = 6.2831855;
static const float SKETCH_CONTOUR_WOBBLES = 6.0;
static const float CONSTELLATION_POINT_STAR_GAIN = 1.0;
static const float RING_INNER = 1.45;
static const float RING_OUTER = 2.3;
static const float RING_INCL = 0.32;
static const float PLANET_QUAD_EXTENT = 2.5;
static const float PLANET_ALPHA_FLOOR = 0.003;
static const uint ERRORBAR_HAS_Y = 1u;
static const uint ERRORBAR_HAS_X = 2u;
static const uint ERRORBAR_STEM = 32u;
static const float JET_BEAM_HALO = 4.0;
static const float JET_KNOT_HALO = 1.7;
static const uint ERRORBAR_STYLE_MASK_COLOR = 1u;
static const uint ERRORBAR_STYLE_MASK_STEM_WIDTH = 2u;
static const uint ERRORBAR_STYLE_MASK_CAP_HALF = 4u;
static const uint ERRORBAR_STYLE_MASK_CAP_WIDTH = 8u;
static const uint BOX_PLOT_PARTS = 3u;
static const uint BOX_PART_BODY = 0u;
static const uint BOX_PART_STROKES = 1u;
static const uint BOX_PART_MARKERS = 2u;
static const uint BOX_FIELD_MEDIAN = 0u;
static const uint BOX_FIELD_Q1_ = 1u;
static const uint BOX_FIELD_Q3_ = 2u;
static const uint BOX_FIELD_WHISKER_LOW = 3u;
static const uint BOX_FIELD_WHISKER_HIGH = 4u;
static const uint BOX_FIELD_MEAN = 5u;
static const uint BOX_FIELD_CI_LOW = 7u;
static const uint BOX_FIELD_CI_HIGH = 8u;
static const uint BOX_LANE_OUTLIER_VALUES = 9u;
static const uint BOX_LANE_OUTLIER_OFFSETS = 10u;
static const uint BOX_LANE_OUTLIER_GROUPS = 11u;
static const uint BOX_LANE_MAX_GROUP = 12u;
static const uint BOX_LANE_BOX_WIDTH = 13u;
static const uint BOX_LANE_VIOLIN_CURVES = 14u;
static const uint BOX_LANE_ABSENT = 4294967295u;
static const uint BOX_PLOT_QUAD_VERTICES = 6u;
static const uint BOX_QUAD_LOW_STEM = 0u;
static const uint BOX_QUAD_LOW_CAP = 1u;
static const uint BOX_QUAD_HIGH_STEM = 2u;
static const uint BOX_QUAD_HIGH_CAP = 3u;
static const uint BOX_QUAD_BODY = 4u;
static const uint BOX_QUAD_MEDIAN = 5u;
static const uint BOX_QUAD_MEAN = 6u;
static const uint BOX_QUAD_OUTLIERS = 7u;
static const uint BOX_PLOT_BASE_VERTICES = 42u;
static const uint BOX_DRAW_STROKE = 0u;
static const uint BOX_DRAW_BODY = 1u;
static const uint BOX_DRAW_MARKER = 2u;
static const uint BOX_MARKER_CIRCLE = 0u;
static const uint BOX_MARKER_SQUARE = 1u;
static const uint BOX_MARKER_DIAMOND = 3u;
static const uint RANGE_LANE_END = 0u;
static const uint RANGE_LANE_START = 1u;
static const uint RANGE_LANE_LOW = 2u;
static const uint RANGE_LANE_HIGH = 3u;
static const uint RANGE_LANE_COLOR = 4u;
static const uint RANGE_LANE_PROGRESS = 5u;
static const uint RANGE_LANE_COLOR_MODE = 6u;
static const uint RANGE_LANE_STATES = 7u;
static const uint RANGE_COLOR_SINGLE = 0u;
static const uint RANGE_COLOR_DIRECTION = 1u;
static const uint RANGE_COLOR_STATE = 2u;
static const uint RANGE_COLOR_ROW = 3u;
static const uint RANGE_SLOT_WHISKER = 0u;
static const uint RANGE_SLOT_CONNECTOR = 1u;
static const uint RANGE_SLOT_UP = 2u;
static const uint RANGE_SLOT_DOWN = 3u;
static const uint RANGE_SLOT_TOTAL = 4u;
static const uint RANGE_SLOT_PROGRESS = 5u;
static const uint RANGE_SLOT_STATES = 6u;
static const uint RANGE_QUAD_WHISKER = 0u;
static const uint RANGE_QUAD_BODY = 1u;
static const uint RANGE_QUAD_CONNECTOR = 2u;
static const uint RANGE_BAR_VERTICES = 18u;
static const uint RANGE_DRAW_FLAT = 0u;
static const uint RANGE_DRAW_BODY = 1u;
static const uint RANGE_LANE_LINK_COUNT = 8u;
static const uint RANGE_LANE_LINK_WIDTH = 9u;
static const uint RANGE_LANE_LINK_HEAD = 10u;
static const uint RANGE_LANE_LINK_INSET = 11u;
static const uint RANGE_LINK_LANES = 12u;
static const uint RANGE_LINK_STRIDE = 3u;
static const float RANGE_LINK_CORNER_PX = 4.0;
static const float RANGE_LINK_TIP_GAP_PX = 1.5;
static const float RANGE_LINK_LEAD_PX = 4.0;
static const float RANGE_LINK_SAME_ROW_PX = 0.5;
static const float RANGE_LINK_CHEVRON_SPREAD = 0.7;
static const uint RANGE_LINK_VERTICES = 6u;
static const uint VIOLIN_LANE_HALVES = 0u;
static const uint VIOLIN_LANE_FIRST_SEGMENTS = 1u;
static const uint VIOLIN_HALF_BASE = 2u;
static const uint VIOLIN_HALF_LANES = 7u;
static const uint VIOLIN_HALF_SIDE = 0u;
static const uint VIOLIN_HALF_VALUES = 1u;
static const uint VIOLIN_HALF_OFFSETS = 2u;
static const uint VIOLIN_HALF_GROUPS = 3u;
static const uint VIOLIN_HALF_COUNT = 4u;
static const uint VIOLIN_HALF_DENSITY = 5u;
static const uint VIOLIN_HALF_SCALE = 6u;
static const uint VIOLIN_SIDE_BOTH = 0u;
static const uint VIOLIN_SIDE_LOW = 1u;
static const uint VIOLIN_SIDE_HIGH = 2u;
static const uint VIOLIN_VERTICES = 6u;
static const uint BOX_POINTS_LANE_VALUES = 0u;
static const uint BAR_ORIENT_HORIZONTAL = 1u;
static const uint BAR_SEGMENTS = 5u;
static const float LABEL_EDGE_PX = 2.0;
static const float LABEL_GAP_EDGE_PX = 0.5;
static const uint VALUE_LABEL_KIND_BARS = 0u;
static const uint VALUE_LABEL_KIND_BOXES = 1u;
static const uint VALUE_LABEL_KIND_RADAR = 2u;
static const uint VALUE_LABEL_KIND_RANGE = 3u;
static const uint VALUE_LABEL_OUTSIDE = 0u;
static const uint VALUE_LABEL_INSIDE = 1u;
static const uint VALUE_LABEL_AUTO = 2u;
static const uint VALUE_LABEL_INSIDE_OR_BESIDE = 3u;
static const uint VALUE_LABEL_VERTICES = 6u;
static const uint DATA_PICK_KIND_VALUE_LABEL = 4u;
static const float VALUE_LABEL_FIT_PAD = 8.0;
static const float VALUE_LABEL_FIT_HEIGHT = 1.4;
static const float VALUE_LABEL_CENTRE_BASELINE = 0.32;
static const float VALUE_LABEL_FLIP_EPSILON = 0.001;
static const bool FIGGY_EXPLICIT_WORKGROUP_ZERO = false;

cbuffer transform : register(b0) { Transform transform; }
cbuffer style : register(b0, space1) { Style style; }
ByteAddressBuffer category_pool : register(t8, space3);
cbuffer category_params : register(b9, space3) { CategoryBarParams category_params; }
ByteAddressBuffer category_lanes : register(t10, space3);
cbuffer bar_style_meta : register(b7, space2) { BarStyleMapMeta bar_style_meta; }
ByteAddressBuffer bar_style_overrides : register(t6, space2);
cbuffer data_pick_query : register(b1, space1) { DataPickQuery data_pick_query; }
groupshared DataPickCandidate data_pick_shared[64];
RWByteAddressBuffer data_pick_partials : register(u3, space1);
ByteAddressBuffer bar_style_slots : register(t5, space2);
ByteAddressBuffer envelope_pool : register(t0, space3);
cbuffer envelope_params : register(b1, space3) { EnvelopeParams envelope_params; }
ByteAddressBuffer envelope_winners : register(t2, space3);
RWByteAddressBuffer envelope_atomic : register(u3, space3);
RWByteAddressBuffer category_stack_extent : register(u11, space3);
ByteAddressBuffer data_pick_pool : register(t2, space1);
RWByteAddressBuffer data_pick_output : register(u8, space1);
cbuffer value_label : register(b4, space1) { ValueLabelParams value_label; }
Texture2D<float4> value_label_atlas : register(t5, space1);
SamplerState nagaSamplerHeap[2048]: register(s0, space0);
SamplerComparisonState nagaComparisonSamplerHeap[2048]: register(s0, space1);
StructuredBuffer<uint> nagaGroup1SamplerIndexArray : register(t1, space255);
static const SamplerState value_label_sampler = nagaSamplerHeap[nagaGroup1SamplerIndexArray[6]];
ByteAddressBuffer value_label_cells : register(t7, space1);

struct VertexOutput_vs_category_bars {
    float2 local_194 : LOC0;
    nointerpolation float4 rect_5 : LOC1;
    nointerpolation float4 radii_1 : LOC2;
    nointerpolation float4 fill_1 : LOC3;
    nointerpolation float4 outline_color : LOC4;
    nointerpolation float4 material : LOC5;
    nointerpolation float4 metrics : LOC6;
    nointerpolation float4 wedge : LOC7;
    nointerpolation float4 arc : LOC8;
    float4 pos : SV_Position;
};

struct FragmentInput_fs_category_bars {
    float2 local_195 : LOC0;
    nointerpolation float4 rect_6 : LOC1;
    nointerpolation float4 radii_2 : LOC2;
    nointerpolation float4 fill_2 : LOC3;
    nointerpolation float4 outline_color_1 : LOC4;
    nointerpolation float4 material_1 : LOC5;
    nointerpolation float4 metrics_1 : LOC6;
    nointerpolation float4 wedge_1 : LOC7;
    nointerpolation float4 arc_1 : LOC8;
    float4 pos_1 : SV_Position;
};

struct VertexOutput_vs_category_bar_selection {
    float2 local_196 : LOC0;
    nointerpolation float4 rect_7 : LOC1;
    nointerpolation float4 radii_3 : LOC2;
    nointerpolation float4 fill_3 : LOC3;
    nointerpolation float4 outline_color_2 : LOC4;
    nointerpolation float4 material_2 : LOC5;
    nointerpolation float4 metrics_2 : LOC6;
    nointerpolation float4 wedge_2 : LOC7;
    nointerpolation float4 arc_2 : LOC8;
    float4 pos_2 : SV_Position;
};

struct FragmentInput_fs_category_bar_selection {
    float2 local_197 : LOC0;
    nointerpolation float4 rect_8 : LOC1;
    nointerpolation float4 radii_4 : LOC2;
    nointerpolation float4 fill_4 : LOC3;
    nointerpolation float4 outline_color_3 : LOC4;
    nointerpolation float4 material_3 : LOC5;
    nointerpolation float4 metrics_3 : LOC6;
    nointerpolation float4 wedge_3 : LOC7;
    nointerpolation float4 arc_3 : LOC8;
    float4 pos_3 : SV_Position;
};

struct VertexOutput_vs_box_plot {
    float2 local_198 : LOC0;
    nointerpolation float4 rect_9 : LOC1;
    nointerpolation float4 radii_5 : LOC2;
    nointerpolation float4 fill_5 : LOC3;
    nointerpolation float4 outline_color_4 : LOC4;
    nointerpolation float4 material_4 : LOC5;
    nointerpolation float4 metrics_4 : LOC6;
    nointerpolation float4 notch : LOC7;
    nointerpolation uint draws : LOC8;
    float4 pos_4 : SV_Position;
};

struct FragmentInput_fs_box_plot {
    float2 local_199 : LOC0;
    nointerpolation float4 rect_10 : LOC1;
    nointerpolation float4 radii_6 : LOC2;
    nointerpolation float4 fill_6 : LOC3;
    nointerpolation float4 outline_color_5 : LOC4;
    nointerpolation float4 material_5 : LOC5;
    nointerpolation float4 metrics_5 : LOC6;
    nointerpolation float4 notch_1 : LOC7;
    nointerpolation uint draws_1 : LOC8;
    float4 pos_5 : SV_Position;
};

struct VertexOutput_vs_box_plot_selection {
    float2 local_200 : LOC0;
    nointerpolation float4 rect_11 : LOC1;
    nointerpolation float4 radii_7 : LOC2;
    nointerpolation float4 fill_7 : LOC3;
    nointerpolation float4 outline_color_6 : LOC4;
    nointerpolation float4 material_6 : LOC5;
    nointerpolation float4 metrics_6 : LOC6;
    nointerpolation float4 notch_2 : LOC7;
    nointerpolation uint draws_2 : LOC8;
    float4 pos_6 : SV_Position;
};

struct FragmentInput_fs_box_plot_selection {
    float2 local_201 : LOC0;
    nointerpolation float4 rect_12 : LOC1;
    nointerpolation float4 radii_8 : LOC2;
    nointerpolation float4 fill_8 : LOC3;
    nointerpolation float4 outline_color_7 : LOC4;
    nointerpolation float4 material_7 : LOC5;
    nointerpolation float4 metrics_7 : LOC6;
    nointerpolation float4 notch_3 : LOC7;
    nointerpolation uint draws_3 : LOC8;
    float4 pos_7 : SV_Position;
};

struct VertexOutput_vs_range_bars {
    float2 local_202 : LOC0;
    nointerpolation float4 rect_13 : LOC1;
    nointerpolation float4 radii_9 : LOC2;
    nointerpolation float4 fill_9 : LOC3;
    nointerpolation float4 outline_color_8 : LOC4;
    nointerpolation float4 material_8 : LOC5;
    nointerpolation float4 metrics_8 : LOC6;
    nointerpolation float4 progress : LOC7;
    nointerpolation uint draws_4 : LOC8;
    float4 pos_8 : SV_Position;
};

struct FragmentInput_fs_range_bars {
    float2 local_203 : LOC0;
    nointerpolation float4 rect_14 : LOC1;
    nointerpolation float4 radii_10 : LOC2;
    nointerpolation float4 fill_10 : LOC3;
    nointerpolation float4 outline_color_9 : LOC4;
    nointerpolation float4 material_9 : LOC5;
    nointerpolation float4 metrics_9 : LOC6;
    nointerpolation float4 progress_1 : LOC7;
    nointerpolation uint draws_5 : LOC8;
    float4 pos_9 : SV_Position;
};

struct VertexOutput_vs_range_bar_selection {
    float2 local_204 : LOC0;
    nointerpolation float4 rect_15 : LOC1;
    nointerpolation float4 radii_11 : LOC2;
    nointerpolation float4 fill_11 : LOC3;
    nointerpolation float4 outline_color_10 : LOC4;
    nointerpolation float4 material_10 : LOC5;
    nointerpolation float4 metrics_10 : LOC6;
    nointerpolation float4 progress_2 : LOC7;
    nointerpolation uint draws_6 : LOC8;
    float4 pos_10 : SV_Position;
};

struct FragmentInput_fs_range_bar_selection {
    float2 local_205 : LOC0;
    nointerpolation float4 rect_16 : LOC1;
    nointerpolation float4 radii_12 : LOC2;
    nointerpolation float4 fill_12 : LOC3;
    nointerpolation float4 outline_color_11 : LOC4;
    nointerpolation float4 material_11 : LOC5;
    nointerpolation float4 metrics_11 : LOC6;
    nointerpolation float4 progress_3 : LOC7;
    nointerpolation uint draws_7 : LOC8;
    float4 pos_11 : SV_Position;
};

struct VertexOutput_vs_range_links {
    float2 local_206 : LOC0;
    nointerpolation float2 link : LOC1;
    nointerpolation float4 color_7 : LOC2;
    float4 pos_12 : SV_Position;
};

struct FragmentInput_fs_range_links {
    float2 local_207 : LOC0;
    nointerpolation float2 link_1 : LOC1;
    nointerpolation float4 color_8 : LOC2;
    float4 pos_13 : SV_Position;
};

struct VertexOutput_vs_range_link_selection {
    float2 local_208 : LOC0;
    nointerpolation float2 link_2 : LOC1;
    nointerpolation float4 color_9 : LOC2;
    float4 pos_14 : SV_Position;
};

struct FragmentInput_fs_range_link_selection {
    float2 local_209 : LOC0;
    nointerpolation float2 link_3 : LOC1;
    nointerpolation float4 color_10 : LOC2;
    float4 pos_15 : SV_Position;
};

struct VertexOutput_vs_violin {
    float2 local_210 : LOC0;
    nointerpolation float4 segment : LOC1;
    nointerpolation float4 neighbours : LOC2;
    nointerpolation float4 frame_1 : LOC3;
    nointerpolation float4 fill_13 : LOC4;
    nointerpolation float4 outline_color_12 : LOC5;
    nointerpolation float4 metrics_12 : LOC6;
    float4 pos_16 : SV_Position;
};

struct FragmentInput_fs_violin {
    float2 local_211 : LOC0;
    nointerpolation float4 segment_1 : LOC1;
    nointerpolation float4 neighbours_1 : LOC2;
    nointerpolation float4 frame_2 : LOC3;
    nointerpolation float4 fill_14 : LOC4;
    nointerpolation float4 outline_color_13 : LOC5;
    nointerpolation float4 metrics_13 : LOC6;
    float4 pos_17 : SV_Position;
};

struct VertexOutput_vs_violin_selection {
    float2 local_212 : LOC0;
    nointerpolation float4 segment_2 : LOC1;
    nointerpolation float4 neighbours_2 : LOC2;
    nointerpolation float4 frame_3 : LOC3;
    nointerpolation float4 fill_15 : LOC4;
    nointerpolation float4 outline_color_14 : LOC5;
    nointerpolation float4 metrics_14 : LOC6;
    float4 pos_18 : SV_Position;
};

struct FragmentInput_fs_violin_selection {
    float2 local_213 : LOC0;
    nointerpolation float4 segment_3 : LOC1;
    nointerpolation float4 neighbours_3 : LOC2;
    nointerpolation float4 frame_4 : LOC3;
    nointerpolation float4 fill_16 : LOC4;
    nointerpolation float4 outline_color_15 : LOC5;
    nointerpolation float4 metrics_15 : LOC6;
    float4 pos_19 : SV_Position;
};

struct VertexOutput_vs_box_points {
    float2 local_214 : LOC0;
    nointerpolation float4 marker : LOC1;
    nointerpolation float4 fill_17 : LOC2;
    nointerpolation float4 metrics_16 : LOC3;
    float4 pos_20 : SV_Position;
};

struct FragmentInput_fs_box_points {
    float2 local_215 : LOC0;
    nointerpolation float4 marker_1 : LOC1;
    nointerpolation float4 fill_18 : LOC2;
    nointerpolation float4 metrics_17 : LOC3;
    float4 pos_21 : SV_Position;
};

struct VertexOutput_vs_box_point_selection {
    float2 local_216 : LOC0;
    nointerpolation float4 marker_2 : LOC1;
    nointerpolation float4 fill_19 : LOC2;
    nointerpolation float4 metrics_18 : LOC3;
    float4 pos_22 : SV_Position;
};

struct FragmentInput_fs_box_point_selection {
    float2 local_217 : LOC0;
    nointerpolation float4 marker_3 : LOC1;
    nointerpolation float4 fill_20 : LOC2;
    nointerpolation float4 metrics_19 : LOC3;
    float4 pos_23 : SV_Position;
};

struct VertexOutput_vs_envelope_bars {
    nointerpolation float4 color_premul : LOC0;
    float4 pos_24 : SV_Position;
};

struct VertexOutput_vs_envelope_mapped_bars {
    nointerpolation float4 color_premul_1 : LOC0;
    float4 pos_25 : SV_Position;
};

struct FragmentInput_fs_main {
    nointerpolation float4 color_premul_2 : LOC0;
    float4 pos_26 : SV_Position;
};

struct VertexOutput_vs_bar_envelope {
    nointerpolation float4 fill_21 : LOC0;
    float4 pos_27 : SV_Position;
};

struct FragmentInput_fs_bar_envelope {
    nointerpolation float4 fill_22 : LOC0;
    float4 pos_28 : SV_Position;
};

struct VertexOutput_vs_bar_selection {
    nointerpolation float4 color_premul_3 : LOC0;
    float4 pos_29 : SV_Position;
};

struct VertexOutput_vs_bar_selection_mapped {
    nointerpolation float4 color_premul_4 : LOC0;
    float4 pos_30 : SV_Position;
};

struct VertexOutput_vs_value_label {
    float2 uv : LOC0;
    float2 local_218 : LOC1;
    nointerpolation float4 under_2 : LOC2;
    nointerpolation float4 split_2 : LOC3;
    nointerpolation float4 bar_15 : LOC4;
    float4 pos_31 : SV_Position;
};

struct FragmentInput_fs_value_label {
    float2 uv_1 : LOC0;
    float2 local_219 : LOC1;
    nointerpolation float4 under_3 : LOC2;
    nointerpolation float4 split_3 : LOC3;
    nointerpolation float4 bar_16 : LOC4;
    float4 pos_32 : SV_Position;
};

struct VertexOutput_vs_value_label_selection {
    float2 local_220 : LOC0;
    nointerpolation float4 rect_17 : LOC1;
    float4 pos_33 : SV_Position;
};

struct FragmentInput_fs_value_label_selection {
    float2 local_221 : LOC0;
    nointerpolation float4 rect_18 : LOC1;
    float4 pos_34 : SV_Position;
};

AxisCuts ConstructAxisCuts(float4 arg0, float4 arg1, float4 arg2, float2 arg3) {
    AxisCuts ret = (AxisCuts)0;
    ret.k0_ = arg0;
    ret.k1_ = arg1;
    ret.k2_ = arg2;
    ret.count_scale = arg3;
    return ret;
}

AxisCuts no_cuts()
{
    const AxisCuts axiscuts = ConstructAxisCuts((0.0).xxxx, (0.0).xxxx, (0.0).xxxx, float2(0.0, 1.0));
    return axiscuts;
}

AxisCuts cuts_of(float4 breaks[6], float4 info, uint axis)
{
    if ((axis == 0u)) {
        const AxisCuts axiscuts_1 = ConstructAxisCuts(breaks[0], breaks[1], breaks[2], float2(info.x, info.z));
        return axiscuts_1;
    }
    const AxisCuts axiscuts_2 = ConstructAxisCuts(breaks[3], breaks[4], breaks[5], float2(info.y, info.w));
    return axiscuts_2;
}

float piece_slope(float a, float da, float b, float db, float s)
{
    if (((b - a) > 1e-7)) {
        return ((db - da) / (b - a));
    }
    return s;
}

float cut_piece_slope(AxisCuts c, uint p_2)
{
    float n_6 = c.count_scale.x;
    float s_15 = c.count_scale.y;
    if ((p_2 == 0u)) {
        const float _e14 = piece_slope(0.0, 0.0, c.k0_.x, c.k0_.z, s_15);
        return _e14;
    }
    if ((p_2 == 1u)) {
        if ((n_6 < 1.5)) {
            const float _e25 = piece_slope(c.k0_.y, c.k0_.w, 1.0, 1.0, s_15);
            return _e25;
        }
        const float _e34 = piece_slope(c.k0_.y, c.k0_.w, c.k1_.x, c.k1_.z, s_15);
        return _e34;
    }
    if ((p_2 == 2u)) {
        if ((n_6 < 2.5)) {
            const float _e45 = piece_slope(c.k1_.y, c.k1_.w, 1.0, 1.0, s_15);
            return _e45;
        }
        const float _e54 = piece_slope(c.k1_.y, c.k1_.w, c.k2_.x, c.k2_.z, s_15);
        return _e54;
    }
    const float _e61 = piece_slope(c.k2_.y, c.k2_.w, 1.0, 1.0, s_15);
    return _e61;
}

float cut_remap(AxisCuts c_1, float t)
{
    bool local_7 = (bool)0;
    bool local_8 = (bool)0;

    float n_7 = c_1.count_scale.x;
    if ((n_7 < 0.5)) {
        return t;
    }
    if ((t < c_1.k0_.x)) {
        const float _e10 = cut_piece_slope(c_1, 0u);
        return (t * _e10);
    }
    if ((t < c_1.k0_.y)) {
        return (c_1.k0_.z + (((t - c_1.k0_.x) / (c_1.k0_.y - c_1.k0_.x)) * (c_1.k0_.w - c_1.k0_.z)));
    }
    if (!((n_7 < 1.5))) {
        local_7 = (t < c_1.k1_.x);
    } else {
        local_7 = true;
    }
    bool _e42 = local_7;
    if (_e42) {
        const float _e49 = cut_piece_slope(c_1, 1u);
        return (c_1.k0_.w + ((t - c_1.k0_.y) * _e49));
    }
    if ((t < c_1.k1_.y)) {
        return (c_1.k1_.z + (((t - c_1.k1_.x) / (c_1.k1_.y - c_1.k1_.x)) * (c_1.k1_.w - c_1.k1_.z)));
    }
    if (!((n_7 < 2.5))) {
        local_8 = (t < c_1.k2_.x);
    } else {
        local_8 = true;
    }
    bool _e82 = local_8;
    if (_e82) {
        const float _e89 = cut_piece_slope(c_1, 2u);
        return (c_1.k1_.w + ((t - c_1.k1_.y) * _e89));
    }
    if ((t < c_1.k2_.y)) {
        return (c_1.k2_.z + (((t - c_1.k2_.x) / (c_1.k2_.y - c_1.k2_.x)) * (c_1.k2_.w - c_1.k2_.z)));
    }
    const float _e119 = cut_piece_slope(c_1, 3u);
    return (c_1.k2_.w + ((t - c_1.k2_.y) * _e119));
}

float2 prob_pq(float2 pair)
{
    return float2((pair.x + pair.y), ((1.0 - pair.x) - pair.y));
}

float prob_normal(float2 pq)
{
    float r = (float)0;
    float z = (float)0;

    float half_2 = (pq.x - 0.5);
    if ((abs(half_2) <= 0.425)) {
        float r_13 = (0.180625 - (half_2 * half_2));
        return ((half_2 * ((((((59.109375 * r_13) + 159.29114) * r_13) + 50.434273) * r_13) + 3.3871326)) / ((((((67.18756 * r_13) + 78.75776) * r_13) + 17.89517) * r_13) + 1.0));
    }
    r = sqrt(-(log(max(min(pq.x, pq.y), PROB_FLOOR))));
    float _e42 = r;
    if ((_e42 <= 5.0)) {
        float _e45 = r;
        r = (_e45 - 1.6);
        float _e48 = r;
        float _e53 = r;
        float _e57 = r;
        float _e61 = r;
        float _e66 = r;
        z = (((((((0.17023821 * _e48) + 1.3067285) * _e53) + 2.7568154) * _e57) + 1.4234372) / ((((0.12021133 * _e61) + 0.73700166) * _e66) + 1.0));
    } else {
        float _e71 = r;
        r = (_e71 - 5.0);
        float _e74 = r;
        float _e79 = r;
        float _e83 = r;
        float _e87 = r;
        float _e92 = r;
        z = (((((((0.017337205 * _e74) + 0.42868295) * _e79) + 3.0812263) * _e83) + 6.657905) / ((((0.012258203 * _e87) + 0.24197894) * _e92) + 1.0));
    }
    float _e97 = z;
    float _e98 = z;
    return ((half_2 < 0.0) ? -(_e98) : _e97);
}

float prob_weibull_w(float2 pq_1)
{
    float p_36 = max(pq_1.x, PROB_FLOOR);
    if ((p_36 < 0.01)) {
        return (p_36 * (1.0 + (p_36 * (0.5 + (p_36 * (0.33333334 + (p_36 * (0.25 + (p_36 * 0.2)))))))));
    }
    return -(log(max(pq_1.y, PROB_FLOOR)));
}

float prob_forward(float2 pair_1, float kind)
{
    const float2 _e2 = prob_pq(pair_1);
    if ((kind < 1.5)) {
        const float _e5 = prob_normal(_e2);
        return _e5;
    }
    if ((kind < 2.5)) {
        const float _e8 = prob_weibull_w(_e2);
        return log(_e8);
    }
    return (log(max(_e2.x, PROB_FLOOR)) - log(max(_e2.y, PROB_FLOOR)));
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
    if ((prob > 0.5)) {
        const float _e13 = prob_forward(v_1, prob);
        float prob_num = ((_e13 - min_hi) - min_lo);
        return (prob_num / range);
    }
    float raw = (v_1.x + v_1.y);
    float linear_num = mad(1.0, (v_1.x - min_hi), (v_1.y - min_lo));
    const float _e26 = maybe_log(raw, is_log_1);
    float log_num = ((_e26 - min_hi) - min_lo);
    if ((is_log_1 > 0.5)) {
        return (log_num / range);
    }
    return lerp((linear_num / range), (log_num / range), is_log_1);
}

float axis_pair_to_t(float2 v_2, float min_hi_1, float max_hi_1, float min_lo_1, float max_lo_1, float is_log_2, float prob_1, float panel_scale, float panel_offset, AxisCuts cuts)
{
    const float _e10 = axis_data_t(v_2, min_hi_1, max_hi_1, min_lo_1, max_lo_1, is_log_2, prob_1);
    const float _e11 = cut_remap(cuts, _e10);
    return mad(_e11, panel_scale, panel_offset);
}

float2 polar_ndc(Transform t_1, float ty, float2 xv)
{
    float4 p_37 = t_1.polar_angle;
    float4 e = t_1.polar_extent;
    float angle = (p_37.y + (p_37.z * (xv.x + xv.y)));
    float rt = ((ty - t_1.data_to_panel_offset.y) / t_1.data_to_panel_scale.y);
    float r_14 = lerp(p_37.w, 1.0, max(rt, 0.0));
    float2 center_ = (((t_1.data_to_panel_offset + (t_1.data_to_panel_scale * 0.5)) * 2.0) - (1.0).xx);
    return (center_ + (((float2(cos(angle), sin(angle)) * r_14) * e.w) * t_1.pixel_to_ndc));
}

float2 data_to_ndc(Transform t_2, float2 xv_1, float2 yv)
{
    const AxisCuts _e22 = cuts_of(t_2.breaks, t_2.break_info, 0u);
    const float _e23 = axis_pair_to_t(xv_1, t_2.data_min.x, t_2.data_max.x, t_2.data_min_lo.x, t_2.data_max_lo.x, t_2.scale_log.x, t_2.scale_prob.x, t_2.data_to_panel_scale.x, t_2.data_to_panel_offset.x, _e22);
    const AxisCuts _e43 = cuts_of(t_2.breaks, t_2.break_info, 1u);
    const float _e44 = axis_pair_to_t(yv, t_2.data_min.y, t_2.data_max.y, t_2.data_min_lo.y, t_2.data_max_lo.y, t_2.scale_log.y, t_2.scale_prob.y, t_2.data_to_panel_scale.y, t_2.data_to_panel_offset.y, _e43);
    if ((t_2.polar_angle.x > 0.5)) {
        const float2 _e49 = polar_ndc(t_2, _e44, xv_1);
        return _e49;
    }
    return ((float2(_e23, _e44) * 2.0) - (1.0).xx);
}

float hash(float2 p_3)
{
    return frac((sin(dot(p_3, float2(127.1, 311.7))) * 43758.547));
}

float noise_(float2 p_4)
{
    float2 i_17 = floor(p_4);
    float2 f = frac(p_4);
    float2 u_3 = ((f * f) * ((3.0).xx - (2.0 * f)));
    const float _e10 = hash(i_17);
    const float _e15 = hash((i_17 + float2(1.0, 0.0)));
    const float _e22 = hash((i_17 + float2(0.0, 1.0)));
    const float _e26 = hash((i_17 + (1.0).xx));
    return lerp(lerp(_e10, _e15, u_3.x), lerp(_e22, _e26, u_3.x), u_3.y);
}

float material_noise(float3 p_5)
{
    float z_1 = floor(p_5.z);
    float f_1 = frac(p_5.z);
    float blend = ((f_1 * f_1) * (3.0 - (2.0 * f_1)));
    const float _e17 = noise_((p_5.xy + (z_1 * float2(37.0, 91.0))));
    const float _e26 = noise_((p_5.xy + ((z_1 + 1.0) * float2(37.0, 91.0))));
    return lerp(_e17, _e26, blend);
}

float material_band(float3 p_6, float3 frequency, float pixels)
{
    float cycles = (max(max(frequency.x, frequency.y), frequency.z) / max(pixels, 1.0));
    float resolved_14 = (1.0 - smoothstep(0.3, 0.85, cycles));
    const float _e17 = material_noise((p_6 * frequency));
    return ((_e17 - 0.5) * resolved_14);
}

uint naga_f2u32(float value) {
    return uint(clamp(value, 0.0, 4294967000.0));
}

float3 material_light(Material m, float3 base_color, float3 n, float3 view, float3 light, float3 tangent)
{
    float3 base = (float3)0;
    float spec = 0.0;
    float lighting = (float)0;
    bool local_9 = (bool)0;
    bool local_10 = (bool)0;

    uint kind_1 = naga_f2u32(m.params.x);
    if ((kind_1 == MATERIAL_FLAT)) {
        return min((base_color + (m.finish.w).xxx), (1.0).xxx);
    }
    float3 half_dir = normalize((light + view));
    float diffuse = max(dot(n, light), 0.0);
    base = base_color;
    lighting = (0.32 + (0.68 * diffuse));
    if ((kind_1 == MATERIAL_CERAMIC)) {
        spec = (pow(max(dot(n, half_dir), 0.0), lerp(120.0, 12.0, m.params.y)) * m.finish.x);
    }
    if (!((kind_1 == MATERIAL_BRUSHED_METAL))) {
        local_9 = (kind_1 == MATERIAL_SATIN_METAL);
    } else {
        local_9 = true;
    }
    bool _e53 = local_9;
    if (_e53) {
        float nh = max(dot(n, half_dir), 0.0);
        float th = dot(tangent, half_dir);
        float3 bitangent = normalize((cross(n, tangent) + float3(1e-5, 0.0, 0.0)));
        float bh = dot(bitangent, half_dir);
        float stretch = lerp(0.15, 0.35, m.params.y);
        spec = ((exp((-((((th * th) / (stretch * stretch)) + ((bh * bh) / 0.65))) / max((nh * nh), 0.01))) * m.finish.x) * 0.8);
        lighting = (0.45 + (0.55 * diffuse));
    }
    if ((kind_1 == MATERIAL_PAPER)) {
        lighting = (0.8 + (0.2 * diffuse));
    }
    if ((kind_1 == MATERIAL_WOOD)) {
        lighting = (0.7 + (0.3 * diffuse));
        spec = (((pow(max(dot(n, half_dir), 0.0), lerp(48.0, 8.0, m.params.y)) * m.finish.x) * 0.025) * (1.0 - m.params.y));
    }
    if ((kind_1 == MATERIAL_TOON)) {
        lighting = ((diffuse > 0.7) ? 1.0 : ((diffuse > 0.3) ? 0.76 : 0.5));
    }
    if ((kind_1 == MATERIAL_ENAMEL)) {
        spec = (pow(max(dot(n, half_dir), 0.0), lerp(180.0, 22.0, m.params.y)) * m.finish.x);
        lighting = (0.65 + (0.35 * diffuse));
    }
    if ((kind_1 == MATERIAL_PEARL)) {
        float fresnel = pow((1.0 - max(dot(n, view), 0.0)), 3.0);
        float3 pearl = ((0.5).xxx + (0.5 * cos((float3(0.0, 2.1, 4.2) + ((dot(n, view) * 9.0)).xxx))));
        float3 _e177 = base;
        base = lerp(_e177, pearl, ((fresnel * m.params.z) * 0.25));
        spec = (pow(max(dot(n, half_dir), 0.0), 32.0) * m.finish.x);
    }
    if (!((kind_1 == MATERIAL_BRUSHED_METAL))) {
        local_10 = (kind_1 == MATERIAL_SATIN_METAL);
    } else {
        local_10 = true;
    }
    bool metal = local_10;
    float3 _e201 = base;
    float _e202 = lighting;
    float _e208 = spec;
    float3 _e210 = base;
    float _e211 = spec;
    return clamp((((_e201 * _e202) + (m.finish.w).xxx) + lerp((_e208).xxx, (_e210 * _e211), (metal ? 0.7 : 0.0))), (0.0).xxx, (1.0).xxx);
}

float3 material_texture(Material m_1, float3 color, float3 p_7, float3 n_1, float3 view_1, float2 brush, float pixels_1)
{
    float3 base_1 = (float3)0;
    bool local_11 = (bool)0;

    uint kind_2 = naga_f2u32(m_1.params.x);
    if ((kind_2 == MATERIAL_FLAT)) {
        return color;
    }
    float ca = cos(m_1.finish.z);
    float sa = sin(m_1.finish.z);
    float2 uv_2 = (float2(((p_7.x * ca) - (p_7.y * sa)), ((p_7.x * sa) + (p_7.y * ca))) * m_1.params.w);
    const float _e38 = noise_(((uv_2 * 90.0) + (m_1.finish.y).xx));
    base_1 = color;
    if ((kind_2 == MATERIAL_CERAMIC)) {
        float3 _e42 = base_1;
        const float _e45 = noise_((uv_2 * 7.0));
        base_1 = (_e42 * (1.0 + (((_e45 - 0.5) * m_1.params.z) * 0.1)));
    }
    if (!((kind_2 == MATERIAL_BRUSHED_METAL))) {
        local_11 = (kind_2 == MATERIAL_SATIN_METAL);
    } else {
        local_11 = true;
    }
    bool _e64 = local_11;
    if (_e64) {
        float frequency_1 = min((450.0 * m_1.params.w), (pixels_1 * 0.4));
        const float _e76 = noise_(float2((brush.x * frequency_1), brush.y));
        float3 _e77 = base_1;
        base_1 = (_e77 * (0.95 + (((_e76 - 0.5) * m_1.params.z) * ((kind_2 == MATERIAL_SATIN_METAL) ? 0.035 : 0.16))));
    }
    if ((kind_2 == MATERIAL_PAPER)) {
        float3 q_1 = (float3(uv_2, (p_7.z * m_1.params.w)) + (m_1.finish.y).xxx);
        float resolution = ((pixels_1 * max(abs(dot(n_1, view_1)), 0.08)) / m_1.params.w);
        const float _e113 = material_band(q_1, (90.0).xxx, resolution);
        const float _e118 = material_band(q_1, float3(32.0, 90.0, 80.0), resolution);
        const float _e121 = material_band(q_1, (22.0).xxx, resolution);
        float3 _e122 = base_1;
        base_1 = (_e122 * (1.0 + (m_1.params.z * (((_e113 * 0.14) + (_e118 * 0.045)) + (_e121 * 0.012)))));
    }
    if ((kind_2 == MATERIAL_WOOD)) {
        float3 q_2 = (float3(uv_2, (p_7.z * m_1.params.w)) + (m_1.finish.y).xxx);
        float resolution_1 = ((pixels_1 * max(abs(dot(n_1, view_1)), 0.08)) / m_1.params.w);
        const float _e160 = material_band(q_2, float3(72.0, 85.0, 90.0), resolution_1);
        const float _e165 = material_band(q_2, float3(150.0, 125.0, 135.0), resolution_1);
        const float _e170 = material_band(q_2, float3(22.0, 28.0, 24.0), resolution_1);
        float3 _e171 = base_1;
        base_1 = (_e171 * (1.0 + (m_1.params.z * (((_e160 * 0.22) + (_e165 * 0.1)) + (_e170 * 0.04)))));
    }
    if ((kind_2 == MATERIAL_HATCH)) {
        float frequency_2 = min((45.0 * m_1.params.w), (pixels_1 * 0.15));
        float hatch = smoothstep(0.15, 0.4, abs(sin(((uv_2.x + uv_2.y) * frequency_2))));
        float3 _e204 = base_1;
        base_1 = (_e204 * (1.0 - (((1.0 - hatch) * m_1.params.z) * 0.35)));
    }
    if ((kind_2 == MATERIAL_MATTE)) {
        float3 _e217 = base_1;
        base_1 = (_e217 * (1.0 + (((_e38 - 0.5) * m_1.params.z) * 0.08)));
    }
    float3 _e228 = base_1;
    return _e228;
}

float3 material_surface(Material m_2, float3 color_1, float3 p_8, float3 n_2, float3 view_2, float3 light_1, float3 tangent_1, float2 brush_1, float pixels_2)
{
    const float3 _e9 = material_texture(m_2, color_1, p_8, n_2, view_2, brush_1, pixels_2);
    const float3 _e10 = material_light(m_2, _e9, n_2, view_2, light_1, tangent_1);
    return _e10;
}

float sdf(float2 p_9, Bar b_1)
{
    float r_1 = (float)0;

    float2 q_3 = (p_9 - ((b_1.rect.xy + b_1.rect.zw) * 0.5));
    r_1 = ((q_3.x >= 0.0) ? b_1.radii.z : b_1.radii.w);
    if ((q_3.y < 0.0)) {
        r_1 = ((q_3.x >= 0.0) ? b_1.radii.y : b_1.radii.x);
    }
    float _e39 = r_1;
    float2 d_7 = ((abs(q_3) - ((b_1.rect.zw - b_1.rect.xy) * 0.5)) + (_e39).xx);
    float _e52 = r_1;
    return ((length(max(d_7, (0.0).xx)) + min(max(d_7.x, d_7.y), 0.0)) - _e52);
}

float3 bar_surface(float2 p_10, Bar b_2)
{
    float2 o = ((p_10 - b_2.rect.xy) / ((b_2.effects.y * BAR_UNIT_PX)).xx);
    bool horizontal_9 = (b_2.outline.z > 0.5);
    float along_3 = (horizontal_9 ? o.x : o.y);
    float across_1 = (horizontal_9 ? o.y : o.x);
    float3 tangent_2 = (horizontal_9 ? float3(1.0, 0.0, 0.0) : float3(0.0, 1.0, 0.0));
    float3 up = float3(0.0, 0.0, 1.0);
    const float3 _e50 = material_surface(b_2.material, b_2.color.xyz, float3(o, 0.0), up, up, float3(-0.39405522, -0.47286627, 0.78811044), tangent_2, float2(across_1, (along_3 * 2.0)), (BAR_UNIT_PX * b_2.effects.y));
    return _e50;
}

float round_intersection(float a_1, float b_3, float r_2)
{
    if ((r_2 < 1e-6)) {
        return max(a_1, b_3);
    }
    return (min(-(r_2), max(a_1, b_3)) + length(max(float2((r_2 + a_1), (r_2 + b_3)), (0.0).xx)));
}

float3 edges(float2 p_11, Sector s_1)
{
    float r_15 = length(p_11);
    if ((s_1.arc.y >= 6.2831755)) {
        return float3((r_15 - 1.0), ((s_1.geometry.w > 0.0) ? (s_1.geometry.w - r_15) : -10.0), -10.0);
    }
    float a_16 = (s_1.arc.x + (s_1.detail.y * 0.5));
    float b_19 = ((s_1.arc.x + s_1.arc.y) - (s_1.detail.y * 0.5));
    float da_1 = dot(p_11, float2(sin(a_16), -(cos(a_16))));
    float db_1 = dot(p_11, float2(-(sin(b_19)), cos(b_19)));
    return float3((r_15 - 1.0), ((s_1.geometry.w > 0.0) ? (s_1.geometry.w - r_15) : -10.0), (((b_19 - a_16) <= 3.1415927) ? max(da_1, db_1) : min(da_1, db_1)));
}

float footprint(float2 p_12, Sector s_2)
{
    float3 d = (float3)0;
    bool local_12 = (bool)0;

    const float3 _e2 = edges(p_12, s_2);
    d = _e2;
    if ((s_2.arc.y >= 6.2831755)) {
        float _e9 = d.x;
        float _e11 = d.y;
        return max(_e9, _e11);
    }
    float cap_1 = min(((1.0 - s_2.geometry.w) * 0.45), (((s_2.arc.y - s_2.detail.y) * max(s_2.geometry.w, 0.2)) * 0.35));
    if ((s_2.geometry.w == 0.0)) {
        local_12 = ((s_2.arc.y - s_2.detail.y) <= 3.1415927);
    } else {
        local_12 = false;
    }
    bool _e46 = local_12;
    if (_e46) {
        float a_17 = (s_2.arc.x + (s_2.detail.y * 0.5));
        float b_20 = ((s_2.arc.x + s_2.arc.y) - (s_2.detail.y * 0.5));
        const float _e78 = round_intersection(dot(p_12, float2(sin(a_17), -(cos(a_17)))), dot(p_12, float2(-(sin(b_20)), cos(b_20))), min(s_2.rounding.x, cap_1));
        d.z = _e78;
    }
    float _e80 = d.x;
    float _e82 = d.z;
    const float _e86 = round_intersection(_e80, _e82, min(s_2.rounding.y, cap_1));
    float _e88 = d.y;
    float _e90 = d.z;
    const float _e94 = round_intersection(_e88, _e90, min(s_2.rounding.x, cap_1));
    return max(_e86, _e94);
}

float2 category_pair(uint base_2, uint row_8)
{
    uint lane = (base_2 + (row_8 * 2u));
    float _e7 = asfloat(category_pool.Load(lane*4));
    float _e12 = asfloat(category_pool.Load((lane + 1u)*4));
    return float2(_e7, _e12);
}

float2 category_value(uint member, uint row_9)
{
    uint _e4 = asuint(category_lanes.Load(member*4));
    const float2 _e5 = category_pair(_e4, row_9);
    return _e5;
}

bool bar_finite(float v_3)
{
    return ((asuint(v_3) & 2139095040u) != 2139095040u);
}

bool category_finite(float2 v_4)
{
    bool local_13 = (bool)0;
    bool local_14 = (bool)0;

    const bool _e2 = bar_finite(v_4.x);
    if (_e2) {
        const bool _e6 = bar_finite(v_4.y);
        local_13 = _e6;
    } else {
        local_13 = false;
    }
    bool _e8 = local_13;
    if (_e8) {
        const bool _e14 = bar_finite((v_4.x + v_4.y));
        local_14 = _e14;
    } else {
        local_14 = false;
    }
    bool _e16 = local_14;
    return _e16;
}

CategoryStack ConstructCategoryStack(float2 arg0, float2 arg1) {
    CategoryStack ret = (CategoryStack)0;
    ret.positive = arg0;
    ret.negative = arg1;
    return ret;
}

CategoryStack category_stack(uint row_10, uint end)
{
    CategoryStack stack = ConstructCategoryStack((0.0).xx, (0.0).xx);
    uint k = 0u;

    uint2 loop_bound = uint2(4294967295u, 4294967295u);
    bool loop_init = true;
    while(true) {
        if (all(loop_bound == uint2(0u, 0u))) { break; }
        loop_bound -= uint2(loop_bound.y == 0u, 1u);
        if (!loop_init) {
            uint _e31 = k;
            k = (_e31 + 1u);
        }
        loop_init = false;
        uint _e10 = k;
        if ((_e10 < end)) {
        } else {
            break;
        }
        {
            uint _e12 = k;
            const float2 _e13 = category_value(_e12, row_10);
            const bool _e14 = category_finite(_e13);
            if (!(_e14)) {
                continue;
            }
            float xv_2 = (_e13.x + _e13.y);
            if ((xv_2 < 0.0)) {
                float2 _e23 = stack.negative;
                stack.negative = (_e23 + _e13);
            } else {
                if ((xv_2 > 0.0)) {
                    float2 _e29 = stack.positive;
                    stack.positive = (_e29 + _e13);
                }
            }
        }
    }
    CategoryStack _e34 = stack;
    const CategoryStack categorystack = _e34;
    return categorystack;
}

CategoryBar ConstructCategoryBar(bool arg0, float4 arg1, float4 arg2, uint arg3, float arg4, bool arg5, float4 arg6, float4 arg7) {
    CategoryBar ret = (CategoryBar)0;
    ret.valid = arg0;
    ret.rect = arg1;
    ret.radii = arg2;
    ret.edges = arg3;
    ret.end_px = arg4;
    ret.exposed = arg5;
    ret.wedge = arg6;
    ret.arc = arg7;
    return ret;
}

CategoryBar category_invalid()
{
    const CategoryBar categorybar = ConstructCategoryBar(false, (0.0).xxxx, (0.0).xxxx, 0u, 0.0, false, (0.0).xxxx, (0.0).xxxx);
    return categorybar;
}

float category_radius_px(float2 v_5)
{
    Transform t_8 = transform;
    const AxisCuts _e18 = no_cuts();
    const float _e19 = axis_pair_to_t(v_5, t_8.data_min.y, t_8.data_max.y, t_8.data_min_lo.y, t_8.data_max_lo.y, t_8.scale_log.y, 0.0, t_8.data_to_panel_scale.y, t_8.data_to_panel_offset.y, _e18);
    float rt_1 = ((_e19 - t_8.data_to_panel_offset.y) / t_8.data_to_panel_scale.y);
    return (lerp(t_8.polar_angle.w, 1.0, max(rt_1, 0.0)) * t_8.polar_extent.w);
}

float4 category_wedge_bounds(float2 centre, float r_inner, float r_outer, float start, float span)
{
    float2 lo = (3.4e38).xx;
    float2 hi = (-3.4e38).xx;
    uint k_1 = 0u;
    int k_2 = int(0);
    bool local_15 = (bool)0;

    uint2 loop_bound_1 = uint2(4294967295u, 4294967295u);
    bool loop_init_1 = true;
    while(true) {
        if (all(loop_bound_1 == uint2(0u, 0u))) { break; }
        loop_bound_1 -= uint2(loop_bound_1.y == 0u, 1u);
        if (!loop_init_1) {
            uint _e36 = k_1;
            k_1 = (_e36 + 1u);
        }
        loop_init_1 = false;
        uint _e13 = k_1;
        if ((_e13 < 4u)) {
        } else {
            break;
        }
        {
            uint _e17 = k_1;
            float a_18 = (((_e17 & 1u) != 0u) ? (start + span) : start);
            uint _e23 = k_1;
            float r_16 = ((_e23 >= 2u) ? r_outer : r_inner);
            float2 q_4 = (centre + (float2(cos(a_18), sin(a_18)) * r_16));
            float2 _e32 = lo;
            lo = min(_e32, q_4);
            float2 _e34 = hi;
            hi = max(_e34, q_4);
        }
    }
    uint2 loop_bound_2 = uint2(4294967295u, 4294967295u);
    bool loop_init_2 = true;
    while(true) {
        if (all(loop_bound_2 == uint2(0u, 0u))) { break; }
        loop_bound_2 -= uint2(loop_bound_2.y == 0u, 1u);
        if (!loop_init_2) {
            int _e66 = k_2;
            k_2 = asint(asuint(_e66) + asuint(int(1)));
        }
        loop_init_2 = false;
        int _e41 = k_2;
        if ((_e41 <= int(8))) {
        } else {
            break;
        }
        {
            int _e44 = k_2;
            float a_19 = ((float(_e44) * TAU) * 0.25);
            if ((a_19 >= start)) {
                local_15 = (a_19 <= (start + span));
            } else {
                local_15 = false;
            }
            bool _e56 = local_15;
            if (_e56) {
                float2 q_5 = (centre + (float2(cos(a_19), sin(a_19)) * r_outer));
                float2 _e62 = lo;
                lo = min(_e62, q_5);
                float2 _e64 = hi;
                hi = max(_e64, q_5);
            }
        }
    }
    float2 _e69 = lo;
    float2 _e70 = hi;
    return float4(_e69, _e70);
}

float2 category_slot_edge(float2 position, float side)
{
    float _e6 = category_params.slot_half.x;
    float _e13 = category_params.slot_half.y;
    return float2((position.x + (side * _e6)), (position.y + (side * _e13)));
}

float2 category_frame_px(float2 ndc, float2 pixel_to_ndc)
{
    return float2(((ndc.x + 1.0) / pixel_to_ndc.x), ((1.0 - ndc.y) / pixel_to_ndc.y));
}

float2 category_px(float2 ndc_1)
{
    float2 _e3 = transform.pixel_to_ndc;
    const float2 _e4 = category_frame_px(ndc_1, _e3);
    return _e4;
}

CategoryBar category_wedge(ResolvedBarStyle resolved, float2 position_1, float2 start_1, float2 end_1, bool exposed)
{
    bool local_16 = (bool)0;
    bool local_17 = (bool)0;
    bool local_18 = (bool)0;
    bool local_19 = (bool)0;
    float2 rounding = (0.0).xx;
    uint edges_1 = 0u;

    float4 p_38 = transform.polar_angle;
    float ring_1 = transform.polar_extent.w;
    if (!((ring_1 > 0.0))) {
        const CategoryBar _e15 = category_invalid();
        const CategoryBar categorybar_1 = _e15;
        return categorybar_1;
    }
    const float2 _e17 = category_slot_edge(position_1, -1.0);
    const float2 _e19 = category_slot_edge(position_1, 1.0);
    float a_low = (p_38.y + (p_38.z * (_e17.x + _e17.y)));
    float a_high = (p_38.y + (p_38.z * (_e19.x + _e19.y)));
    float dir_2 = sign((a_high - a_low));
    float slot_span = abs((a_high - a_low));
    const float _e38 = category_radius_px(start_1);
    const float _e39 = category_radius_px(end_1);
    const bool _e40 = bar_finite(_e38);
    if (!(!(_e40))) {
        const bool _e45 = bar_finite(_e39);
        local_16 = !(_e45);
    } else {
        local_16 = true;
    }
    bool _e48 = local_16;
    if (!(_e48)) {
        const bool _e52 = bar_finite(slot_span);
        local_17 = !(_e52);
    } else {
        local_17 = true;
    }
    bool _e55 = local_17;
    if (_e55) {
        const CategoryBar _e56 = category_invalid();
        const CategoryBar categorybar_2 = _e56;
        return categorybar_2;
    }
    uint _e59 = category_params.mode;
    bool grouped_2 = (_e59 == CATEGORY_BAR_MODE_GROUPED);
    uint _e64 = category_params.members;
    float per_slot = (grouped_2 ? float(_e64) : 1.0);
    float span_1 = (slot_span * clamp(resolved.width_ratio, 0.0, 1.0));
    float gap_2 = (max(resolved.gap_px, 0.0) / ring_1);
    float thickness_2 = ((span_1 - (gap_2 * (per_slot - 1.0))) / per_slot);
    float r_outer_1 = max(_e38, _e39);
    float r_inner_1 = min(_e38, _e39);
    if (!(!((thickness_2 > 0.0)))) {
        local_18 = !((r_outer_1 > r_inner_1));
    } else {
        local_18 = true;
    }
    bool _e93 = local_18;
    if (!(_e93)) {
        local_19 = !((r_outer_1 > 0.0));
    } else {
        local_19 = true;
    }
    bool _e101 = local_19;
    if (_e101) {
        const CategoryBar _e102 = category_invalid();
        const CategoryBar categorybar_3 = _e102;
        return categorybar_3;
    }
    uint _e108 = category_params.member;
    float first = (a_low + (dir_2 * (((slot_span - span_1) * 0.5) + (grouped_2 ? (float(_e108) * (thickness_2 + gap_2)) : 0.0))));
    float2 _e119 = transform.data_to_panel_offset;
    float2 _e122 = transform.data_to_panel_scale;
    const float2 _e131 = category_px((((_e119 + (_e122 * 0.5)) * 2.0) - (1.0).xx));
    float raw_start = -((min(first, (first + (dir_2 * thickness_2))) + thickness_2));
    float arc_start = (raw_start - (floor((raw_start / TAU)) * TAU));
    const float4 _e143 = category_wedge_bounds(_e131, r_inner_1, r_outer_1, arc_start, thickness_2);
    bool outward = (_e39 >= _e38);
    float r_17 = (min(min(max(resolved.finish.x, 0.0), ((r_outer_1 - r_inner_1) * 0.5)), ((thickness_2 * r_outer_1) * 0.5)) / r_outer_1);
    if (exposed) {
        rounding = (outward ? float2(0.0, r_17) : float2(r_17, 0.0));
    }
    if (!(grouped_2)) {
        uint start_edge_1 = (outward ? CATEGORY_EDGE_BOTTOM : CATEGORY_EDGE_TOP);
        uint end_edge_1 = (outward ? CATEGORY_EDGE_TOP : CATEGORY_EDGE_BOTTOM);
        if (((start_1.x + start_1.y) != 0.0)) {
            uint _e180 = edges_1;
            edges_1 = (_e180 | start_edge_1);
        }
        if (!(exposed)) {
            uint _e183 = edges_1;
            edges_1 = (_e183 | end_edge_1);
        }
    }
    uint _e188 = edges_1;
    float _e192 = rounding.x;
    float _e194 = rounding.y;
    const CategoryBar categorybar_4 = ConstructCategoryBar(true, _e143, (0.0).xxxx, _e188, _e39, exposed, float4(_e131, r_outer_1, (r_inner_1 / r_outer_1)), float4(arc_start, thickness_2, _e192, _e194));
    return categorybar_4;
}

Material ConstructMaterial(float4 arg0, float4 arg1) {
    Material ret = (Material)0;
    ret.params = arg0;
    ret.finish = arg1;
    return ret;
}

Sector ConstructSector(float4 arg0, float4 arg1, float4 arg2, Material arg3, float4 arg4, float4 arg5, float4 arg6, float4 arg7, float4 arg8, float4 arg9) {
    Sector ret = (Sector)0;
    ret.geometry = arg0;
    ret.arc = arg1;
    ret.color = arg2;
    ret.material = arg3;
    ret.detail = arg4;
    ret.rounding = arg5;
    ret.outline = arg6;
    ret.outline_color = arg7;
    ret.effects = arg8;
    ret.light = arg9;
    return ret;
}

Sector category_wedge_sector(CategoryBar bar)
{
    const Sector sector = ConstructSector(bar.wedge, float4(bar.arc.x, bar.arc.y, 0.0, 0.0), (0.0).xxxx, ConstructMaterial((0.0).xxxx, (0.0).xxxx), (0.0).xxxx, float4(bar.arc.z, bar.arc.w, 0.0, 0.0), (0.0).xxxx, (0.0).xxxx, (0.0).xxxx, (0.0).xxxx);
    return sector;
}

float category_wedge_distance(float2 p_13, CategoryBar bar_1)
{
    const Sector _e9 = category_wedge_sector(bar_1);
    const float _e10 = footprint(((p_13 - bar_1.wedge.xy) / (bar_1.wedge.z).xx), _e9);
    return (_e10 * bar_1.wedge.z);
}

ResolvedBarStyle ConstructResolvedBarStyle(float4 arg0, float4 arg1, float arg2, float arg3, float arg4, float4 arg5, float4 arg6) {
    ResolvedBarStyle ret = (ResolvedBarStyle)0;
    ret.fill_color_premul = arg0;
    ret.border_color_premul = arg1;
    ret.border_width_px = arg2;
    ret.gap_px = arg3;
    ret.width_ratio = arg4;
    ret.material = arg5;
    ret.finish = arg6;
    return ret;
}

ResolvedBarStyle category_base_style()
{
    float4 _e2 = style.color_premul;
    float4 _e6 = style.dash[0];
    float _e9 = style.line_width_px;
    float _e14 = category_params.gap_px;
    float _e17 = category_params.group_width;
    float4 _e21 = style.dash[1];
    float _e24 = category_params.corner_radius_px;
    float _e27 = category_params.emphasis;
    const ResolvedBarStyle resolvedbarstyle = ConstructResolvedBarStyle(_e2, _e6, max(_e9, 0.0), _e14, _e17, _e21, float4(_e24, _e27, 0.0, 0.0));
    return resolvedbarstyle;
}

ResolvedBarStyle category_geometry_style()
{
    float _e6 = category_params.gap_px;
    float _e9 = category_params.group_width;
    float _e14 = category_params.corner_radius_px;
    float _e17 = category_params.emphasis;
    const ResolvedBarStyle resolvedbarstyle_1 = ConstructResolvedBarStyle((0.0).xxxx, (0.0).xxxx, 0.0, _e6, _e9, (0.0).xxxx, float4(_e14, _e17, 0.0, 0.0));
    return resolvedbarstyle_1;
}

CategoryBar category_bar(uint row_11, ResolvedBarStyle resolved_1)
{
    bool local_20 = (bool)0;
    float2 start_2 = (0.0).xx;
    float2 end_2 = (float2)0;
    bool exposed_1 = true;
    float largest = 0.0;
    uint k_3 = 0u;
    float total = 0.0;
    uint k_4 = 0u;
    bool local_21 = (bool)0;
    bool local_22 = (bool)0;
    bool local_23 = (bool)0;
    float below = 0.0;
    uint k_5 = 0u;
    bool local_24 = (bool)0;
    uint k_6 = (uint)0;
    bool local_25 = (bool)0;
    float4 px4_ = (0.0).xxxx;
    uint k_7 = 0u;
    bool local_26 = (bool)0;
    bool local_27 = (bool)0;
    float4 rect = (float4)0;
    float4 radii = (0.0).xxxx;
    uint edges_2 = 0u;
    uint start_edge = CATEGORY_EDGE_BOTTOM;
    uint end_edge = CATEGORY_EDGE_TOP;

    Transform tf = transform;
    uint _e6 = category_params.count;
    if ((row_11 >= _e6)) {
        const CategoryBar _e8 = category_invalid();
        const CategoryBar categorybar_5 = _e8;
        return categorybar_5;
    }
    uint member_3 = category_params.member;
    const float2 _e12 = category_value(member_3, row_11);
    uint _e15 = category_params.positions;
    const float2 _e16 = category_pair(_e15, row_11);
    const bool _e17 = category_finite(_e12);
    if (!(!(_e17))) {
        const bool _e22 = category_finite(_e16);
        local_20 = !(_e22);
    } else {
        local_20 = true;
    }
    bool _e25 = local_20;
    if (_e25) {
        const CategoryBar _e26 = category_invalid();
        const CategoryBar categorybar_6 = _e26;
        return categorybar_6;
    }
    float value_4 = (_e12.x + _e12.y);
    if ((value_4 == 0.0)) {
        const CategoryBar _e32 = category_invalid();
        const CategoryBar categorybar_7 = _e32;
        return categorybar_7;
    }
    uint mode = category_params.mode;
    end_2 = _e12;
    if ((mode == CATEGORY_BAR_MODE_PERCENT)) {
        uint2 loop_bound_3 = uint2(4294967295u, 4294967295u);
        bool loop_init_3 = true;
        while(true) {
            if (all(loop_bound_3 == uint2(0u, 0u))) { break; }
            loop_bound_3 -= uint2(loop_bound_3.y == 0u, 1u);
            if (!loop_init_3) {
                uint _e61 = k_3;
                k_3 = (_e61 + 1u);
            }
            loop_init_3 = false;
            uint _e48 = k_3;
            uint _e51 = category_params.members;
            if ((_e48 < _e51)) {
            } else {
                break;
            }
            {
                uint _e53 = k_3;
                const float2 _e54 = category_value(_e53, row_11);
                const bool _e55 = category_finite(_e54);
                if (_e55) {
                    float _e56 = largest;
                    largest = max(_e56, (_e54.x + _e54.y));
                }
            }
        }
        uint2 loop_bound_4 = uint2(4294967295u, 4294967295u);
        bool loop_init_4 = true;
        while(true) {
            if (all(loop_bound_4 == uint2(0u, 0u))) { break; }
            loop_bound_4 -= uint2(loop_bound_4.y == 0u, 1u);
            if (!loop_init_4) {
                uint _e90 = k_4;
                k_4 = (_e90 + 1u);
            }
            loop_init_4 = false;
            uint _e68 = k_4;
            uint _e71 = category_params.members;
            if ((_e68 < _e71)) {
            } else {
                break;
            }
            {
                uint _e73 = k_4;
                const float2 _e74 = category_value(_e73, row_11);
                const bool _e75 = category_finite(_e74);
                if (_e75) {
                    float _e78 = largest;
                    local_21 = (_e78 > 0.0);
                } else {
                    local_21 = false;
                }
                bool _e82 = local_21;
                if (_e82) {
                    float _e83 = total;
                    float _e87 = largest;
                    total = (_e83 + ((_e74.x + _e74.y) / _e87));
                }
            }
        }
        float _e93 = largest;
        if (!(!((_e93 > 0.0)))) {
            float _e100 = total;
            local_22 = !((_e100 > 0.0));
        } else {
            local_22 = true;
        }
        bool _e105 = local_22;
        if (!(_e105)) {
            local_23 = (value_4 < 0.0);
        } else {
            local_23 = true;
        }
        bool _e112 = local_23;
        if (_e112) {
            const CategoryBar _e113 = category_invalid();
            const CategoryBar categorybar_8 = _e113;
            return categorybar_8;
        }
        uint2 loop_bound_5 = uint2(4294967295u, 4294967295u);
        bool loop_init_5 = true;
        while(true) {
            if (all(loop_bound_5 == uint2(0u, 0u))) { break; }
            loop_bound_5 -= uint2(loop_bound_5.y == 0u, 1u);
            if (!loop_init_5) {
                uint _e154 = k_5;
                k_5 = (_e154 + 1u);
            }
            loop_init_5 = false;
            uint _e118 = k_5;
            uint _e121 = category_params.members;
            if ((_e118 < _e121)) {
            } else {
                break;
            }
            {
                uint _e123 = k_5;
                const float2 _e124 = category_value(_e123, row_11);
                const bool _e125 = category_finite(_e124);
                if (!(!(_e125))) {
                    local_24 = !(((_e124.x + _e124.y) > 0.0));
                } else {
                    local_24 = true;
                }
                bool _e137 = local_24;
                if (_e137) {
                    continue;
                }
                uint _e138 = k_5;
                if ((_e138 < member_3)) {
                    float _e140 = below;
                    float _e144 = largest;
                    float _e146 = total;
                    below = (_e140 + ((((_e124.x + _e124.y) / _e144) / _e146) * 100.0));
                } else {
                    uint _e151 = k_5;
                    if ((_e151 > member_3)) {
                        exposed_1 = false;
                    }
                }
            }
        }
        float _e157 = below;
        start_2 = float2(_e157, 0.0);
        float _e160 = below;
        float _e161 = largest;
        float _e163 = total;
        bool _e168 = exposed_1;
        end_2 = float2((_e168 ? 100.0 : (_e160 + (((value_4 / _e161) / _e163) * 100.0))), 0.0);
    } else {
        if ((mode == CATEGORY_BAR_MODE_STACKED)) {
            const CategoryStack _e175 = category_stack(row_11, member_3);
            k_6 = (member_3 + 1u);
            uint2 loop_bound_6 = uint2(4294967295u, 4294967295u);
            bool loop_init_6 = true;
            while(true) {
                if (all(loop_bound_6 == uint2(0u, 0u))) { break; }
                loop_bound_6 -= uint2(loop_bound_6.y == 0u, 1u);
                if (!loop_init_6) {
                    uint _e203 = k_6;
                    k_6 = (_e203 + 1u);
                }
                loop_init_6 = false;
                uint _e179 = k_6;
                uint _e182 = category_params.members;
                if ((_e179 < _e182)) {
                } else {
                    break;
                }
                {
                    uint _e184 = k_6;
                    const float2 _e185 = category_value(_e184, row_11);
                    const bool _e186 = category_finite(_e185);
                    if (!(_e186)) {
                        continue;
                    }
                    float xv_3 = (_e185.x + _e185.y);
                    if ((xv_3 != 0.0)) {
                        local_25 = ((xv_3 < 0.0) == (value_4 < 0.0));
                    } else {
                        local_25 = false;
                    }
                    bool _e201 = local_25;
                    if (_e201) {
                        exposed_1 = false;
                    }
                }
            }
            start_2 = ((value_4 < 0.0) ? _e175.negative : _e175.positive);
            float2 _e211 = start_2;
            end_2 = (_e211 + _e12);
        }
    }
    uint _e215 = category_params.wedge;
    if ((_e215 != 0u)) {
        float2 _e218 = start_2;
        float2 _e219 = end_2;
        bool _e220 = exposed_1;
        const CategoryBar _e221 = category_wedge(resolved_1, _e16, _e218, _e219, _e220);
        const CategoryBar categorybar_9 = _e221;
        return categorybar_9;
    }
    uint _e224 = category_params.horizontal;
    bool horizontal_10 = (_e224 != 0u);
    const float2 _e228 = category_slot_edge(_e16, -1.0);
    const float2 _e230 = category_slot_edge(_e16, 1.0);
    uint2 loop_bound_7 = uint2(4294967295u, 4294967295u);
    bool loop_init_7 = true;
    while(true) {
        if (all(loop_bound_7 == uint2(0u, 0u))) { break; }
        loop_bound_7 -= uint2(loop_bound_7.y == 0u, 1u);
        if (!loop_init_7) {
            uint _e266 = k_7;
            k_7 = (_e266 + 1u);
        }
        loop_init_7 = false;
        uint _e236 = k_7;
        if ((_e236 < 4u)) {
        } else {
            break;
        }
        {
            uint _e239 = k_7;
            bool along_4 = (_e239 < 2u);
            float2 _e242 = start_2;
            float2 _e243 = end_2;
            uint _e244 = k_7;
            float2 value_5 = ((_e244 == 1u) ? _e243 : _e242);
            uint _e248 = k_7;
            float2 cross_1 = (along_4 ? _e16 : ((_e248 == 2u) ? _e228 : _e230));
            const float2 _e255 = data_to_ndc(tf, (horizontal_10 ? value_5 : cross_1), (horizontal_10 ? cross_1 : value_5));
            const float2 _e256 = category_px(_e255);
            uint _e257 = k_7;
            px4_[min(uint(_e257), 3u)] = (along_4 ? (horizontal_10 ? _e256.x : _e256.y) : (horizontal_10 ? _e256.y : _e256.x));
        }
    }
    float a_20 = px4_.x;
    float b_21 = px4_.y;
    float slot_a_1 = px4_.z;
    float slot_b_1 = px4_.w;
    bool grouped_3 = (mode == CATEGORY_BAR_MODE_GROUPED);
    uint _e281 = category_params.members;
    float per_slot_1 = (grouped_3 ? float(_e281) : 1.0);
    float slot_4 = abs((slot_b_1 - slot_a_1));
    float span_2 = (slot_4 * clamp(resolved_1.width_ratio, 0.0, 1.0));
    float gap_3 = max(resolved_1.gap_px, 0.0);
    float thickness_3 = ((span_2 - (gap_3 * (per_slot_1 - 1.0))) / per_slot_1);
    if (!(!((thickness_3 > 0.0)))) {
        const bool _e306 = bar_finite(a_20);
        local_26 = !(_e306);
    } else {
        local_26 = true;
    }
    bool _e309 = local_26;
    if (!(_e309)) {
        const bool _e313 = bar_finite(b_21);
        local_27 = !(_e313);
    } else {
        local_27 = true;
    }
    bool _e316 = local_27;
    if (_e316) {
        const CategoryBar _e317 = category_invalid();
        const CategoryBar categorybar_10 = _e317;
        return categorybar_10;
    }
    float across_2 = ((((slot_a_1 + slot_b_1) * 0.5) - (span_2 * 0.5)) + (grouped_3 ? (float(member_3) * (thickness_3 + gap_3)) : 0.0));
    if (horizontal_10) {
        rect = float4(min(a_20, b_21), across_2, max(a_20, b_21), (across_2 + thickness_3));
    } else {
        rect = float4(across_2, min(a_20, b_21), (across_2 + thickness_3), max(a_20, b_21));
    }
    float _e340 = rect.w;
    float _e342 = rect.y;
    float _e345 = rect.z;
    float _e347 = rect.x;
    float extent = (horizontal_10 ? (_e345 - _e347) : (_e340 - _e342));
    if (!((extent > 0.0))) {
        const CategoryBar _e353 = category_invalid();
        const CategoryBar categorybar_11 = _e353;
        return categorybar_11;
    }
    float r_18 = min(min(max(resolved_1.finish.x, 0.0), (thickness_3 * 0.5)), (extent * 0.5));
    bool positive_value = (value_4 >= 0.0);
    bool _e369 = exposed_1;
    if (_e369) {
        if (horizontal_10) {
            radii = (positive_value ? float4(0.0, r_18, r_18, 0.0) : float4(r_18, 0.0, 0.0, r_18));
        } else {
            radii = (positive_value ? float4(r_18, r_18, 0.0, 0.0) : float4(0.0, 0.0, r_18, r_18));
        }
    }
    if (!(grouped_3)) {
        if (horizontal_10) {
            start_edge = (positive_value ? CATEGORY_EDGE_LEFT : CATEGORY_EDGE_RIGHT);
            end_edge = (positive_value ? CATEGORY_EDGE_RIGHT : CATEGORY_EDGE_LEFT);
        } else {
            start_edge = (positive_value ? CATEGORY_EDGE_BOTTOM : CATEGORY_EDGE_TOP);
            end_edge = (positive_value ? CATEGORY_EDGE_TOP : CATEGORY_EDGE_BOTTOM);
        }
        float _e404 = start_2.x;
        float _e406 = start_2.y;
        if (((_e404 + _e406) != 0.0)) {
            uint _e410 = edges_2;
            uint _e411 = start_edge;
            edges_2 = (_e410 | _e411);
        }
        bool _e413 = exposed_1;
        if (!(_e413)) {
            uint _e415 = edges_2;
            uint _e416 = end_edge;
            edges_2 = (_e415 | _e416);
        }
    }
    float4 _e419 = rect;
    float4 _e420 = radii;
    uint _e421 = edges_2;
    bool _e422 = exposed_1;
    const CategoryBar categorybar_12 = ConstructCategoryBar(true, _e419, _e420, _e421, b_21, _e422, (0.0).xxxx, (0.0).xxxx);
    return categorybar_12;
}

Bar ConstructBar(float4 arg0, float4 arg1, float4 arg2, Material arg3, float4 arg4, float4 arg5, float4 arg6) {
    Bar ret = (Bar)0;
    ret.rect = arg0;
    ret.radii = arg1;
    ret.color = arg2;
    ret.material = arg3;
    ret.outline = arg4;
    ret.outline_color = arg5;
    ret.effects = arg6;
    return ret;
}

float category_bar_distance(float2 p_14, CategoryBar bar_2)
{
    if ((bar_2.wedge.z > 0.0)) {
        const float _e6 = category_wedge_distance(p_14, bar_2);
        return _e6;
    }
    Bar shape_1 = ConstructBar(bar_2.rect, bar_2.radii, (0.0).xxxx, ConstructMaterial((0.0).xxxx, (0.0).xxxx), (0.0).xxxx, (0.0).xxxx, (0.0).xxxx);
    const float _e23 = sdf(p_14, shape_1);
    return _e23;
}

bool category_bar_unowned(float2 p_15, CategoryBar bar_3)
{
    bool local_28 = (bool)0;
    bool local_29 = (bool)0;
    bool local_30 = (bool)0;
    bool local_31 = (bool)0;
    bool local_32 = (bool)0;
    bool local_33 = (bool)0;
    bool local_34 = (bool)0;
    bool local_35 = (bool)0;
    bool local_36 = (bool)0;
    bool local_37 = (bool)0;

    if ((bar_3.wedge.z > 0.0)) {
        float r_19 = length((p_15 - bar_3.wedge.xy));
        if (((bar_3.edges & CATEGORY_EDGE_BOTTOM) != 0u)) {
            local_28 = (r_19 < (bar_3.wedge.z * bar_3.wedge.w));
        } else {
            local_28 = false;
        }
        bool _e24 = local_28;
        if (!(_e24)) {
            if (((bar_3.edges & CATEGORY_EDGE_TOP) != 0u)) {
                local_30 = (r_19 >= bar_3.wedge.z);
            } else {
                local_30 = false;
            }
            bool _e39 = local_30;
            local_29 = _e39;
        } else {
            local_29 = true;
        }
        bool _e41 = local_29;
        return _e41;
    }
    if (((bar_3.edges & CATEGORY_EDGE_LEFT) != 0u)) {
        local_31 = (p_15.x < bar_3.rect.x);
    } else {
        local_31 = false;
    }
    bool _e54 = local_31;
    if (!(_e54)) {
        if (((bar_3.edges & CATEGORY_EDGE_RIGHT) != 0u)) {
            local_33 = (p_15.x >= bar_3.rect.z);
        } else {
            local_33 = false;
        }
        bool _e70 = local_33;
        local_32 = _e70;
    } else {
        local_32 = true;
    }
    bool _e72 = local_32;
    if (!(_e72)) {
        if (((bar_3.edges & CATEGORY_EDGE_TOP) != 0u)) {
            local_35 = (p_15.y < bar_3.rect.y);
        } else {
            local_35 = false;
        }
        bool _e88 = local_35;
        local_34 = _e88;
    } else {
        local_34 = true;
    }
    bool _e90 = local_34;
    if (!(_e90)) {
        if (((bar_3.edges & CATEGORY_EDGE_BOTTOM) != 0u)) {
            local_37 = (p_15.y >= bar_3.rect.w);
        } else {
            local_37 = false;
        }
        bool _e106 = local_37;
        local_36 = _e106;
    } else {
        local_36 = true;
    }
    bool _e108 = local_36;
    return _e108;
}

float2 category_bar_sample(float2 p_16, CategoryBar bar_4)
{
    float rc = (float)0;
    float2 s_3 = (float2)0;

    if ((bar_4.wedge.z > 0.0)) {
        float2 d_8 = (p_16 - bar_4.wedge.xy);
        float r_20 = length(d_8);
        if (!((r_20 > 0.0))) {
            return p_16;
        }
        rc = r_20;
        if (((bar_4.edges & CATEGORY_EDGE_BOTTOM) != 0u)) {
            float _e19 = rc;
            rc = max(_e19, (bar_4.wedge.z * bar_4.wedge.w));
        }
        if (((bar_4.edges & CATEGORY_EDGE_TOP) != 0u)) {
            float _e31 = rc;
            rc = min(_e31, bar_4.wedge.z);
        }
        float _e37 = rc;
        return (bar_4.wedge.xy + (d_8 * (_e37 / r_20)));
    }
    s_3 = p_16;
    if (((bar_4.edges & CATEGORY_EDGE_LEFT) != 0u)) {
        float _e49 = s_3.x;
        s_3.x = max(_e49, bar_4.rect.x);
    }
    if (((bar_4.edges & CATEGORY_EDGE_RIGHT) != 0u)) {
        float _e60 = s_3.x;
        s_3.x = min(_e60, bar_4.rect.z);
    }
    if (((bar_4.edges & CATEGORY_EDGE_TOP) != 0u)) {
        float _e71 = s_3.y;
        s_3.y = max(_e71, bar_4.rect.y);
    }
    if (((bar_4.edges & CATEGORY_EDGE_BOTTOM) != 0u)) {
        float _e82 = s_3.y;
        s_3.y = min(_e82, bar_4.rect.w);
    }
    float2 _e86 = s_3;
    return _e86;
}

uint naga_mod(uint lhs, uint rhs) {
    return lhs % (rhs == 0u ? 1u : rhs);
}

typedef uint ret_Constructarray6_uint_[6];
ret_Constructarray6_uint_ Constructarray6_uint_(uint arg0, uint arg1, uint arg2, uint arg3, uint arg4, uint arg5) {
    uint ret[6] = { arg0, arg1, arg2, arg3, arg4, arg5 };
    return ret;
}

CategoryVsOut category_vertex(uint vi_14, uint row_12, ResolvedBarStyle resolved_2)
{
    CategoryVsOut out_8 = (CategoryVsOut)0;
    uint corner_map_1[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    const CategoryBar _e4 = category_bar(row_12, resolved_2);
    out_8.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_8.local = (0.0).xx;
    out_8.rect = _e4.rect;
    out_8.radii = _e4.radii;
    out_8.wedge = _e4.wedge;
    out_8.arc = _e4.arc;
    out_8.fill = resolved_2.fill_color_premul;
    out_8.outline_color = resolved_2.border_color_premul;
    out_8.material = resolved_2.material;
    uint _e30 = category_params.seed;
    uint seed_2 = naga_mod((_e30 ^ (row_12 * 2654435761u)), 4096u);
    out_8.metrics = float4(resolved_2.border_width_px, resolved_2.finish.y, float(seed_2), float(_e4.edges));
    if (!(_e4.valid)) {
        CategoryVsOut _e46 = out_8;
        const CategoryVsOut categoryvsout = _e46;
        return categoryvsout;
    }
    uint corner = corner_map_1[min(uint(naga_mod(vi_14, 6u)), 5u)];
    float2 lo_6 = (_e4.rect.xy - (1.0).xx);
    float2 hi_6 = (_e4.rect.zw + (1.0).xx);
    float2 p_39 = float2((((corner & 1u) != 0u) ? hi_6.x : lo_6.x), ((corner >= 2u) ? hi_6.y : lo_6.y));
    out_8.local = p_39;
    float _e88 = transform.pixel_to_ndc.x;
    float _e96 = transform.pixel_to_ndc.y;
    out_8.pos = float4(((p_39.x * _e88) - 1.0), (1.0 - (p_39.y * _e96)), 0.0, 1.0);
    CategoryVsOut _e103 = out_8;
    const CategoryVsOut categoryvsout_1 = _e103;
    return categoryvsout_1;
}

ResolvedBarStyle apply_bar_style_slot(ResolvedBarStyle base_3, BarStyleSlot slot)
{
    ResolvedBarStyle out_9 = (ResolvedBarStyle)0;

    uint mask = naga_f2u32(slot.params.w);
    out_9 = base_3;
    if (((mask & BAR_STYLE_MASK_FILL) != 0u)) {
        out_9.fill_color_premul = slot.fill_color_premul;
    }
    if (((mask & BAR_STYLE_MASK_BORDER_COLOR) != 0u)) {
        out_9.border_color_premul = slot.border_color_premul;
    }
    if (((mask & BAR_STYLE_MASK_BORDER_WIDTH) != 0u)) {
        out_9.border_width_px = max(slot.params.x, 0.0);
    }
    if (((mask & BAR_STYLE_MASK_GAP) != 0u)) {
        out_9.gap_px = max(slot.params.y, 0.0);
    }
    if (((mask & BAR_STYLE_MASK_WIDTH_RATIO) != 0u)) {
        out_9.width_ratio = clamp(slot.params.z, 0.0, 1.0);
    }
    if (((mask & BAR_STYLE_MASK_MATERIAL) != 0u)) {
        out_9.material = slot.material;
        out_9.finish = slot.finish;
    }
    ResolvedBarStyle _e54 = out_9;
    const ResolvedBarStyle resolvedbarstyle_2 = _e54;
    return resolvedbarstyle_2;
}

BarStyleSlot ConstructBarStyleSlot(float4 arg0, float4 arg1, float4 arg2, float4 arg3, float4 arg4) {
    BarStyleSlot ret = (BarStyleSlot)0;
    ret.fill_color_premul = arg0;
    ret.border_color_premul = arg1;
    ret.params = arg2;
    ret.material = arg3;
    ret.finish = arg4;
    return ret;
}

BarStyleOverride ConstructBarStyleOverride(uint arg0, uint arg1, uint arg2, uint arg3, float4 arg4, float4 arg5, float4 arg6, float4 arg7, float4 arg8) {
    BarStyleOverride ret = (BarStyleOverride)0;
    ret.bin_index = arg0;
    ret._pad0_ = arg1;
    ret._pad1_ = arg2;
    ret._pad2_ = arg3;
    ret.fill_color_premul = arg4;
    ret.border_color_premul = arg5;
    ret.params = arg6;
    ret.material = arg7;
    ret.finish = arg8;
    return ret;
}

ResolvedBarStyle resolve_bar_style(ResolvedBarStyle base_4, uint inst_3)
{
    ResolvedBarStyle out_10 = (ResolvedBarStyle)0;
    uint i_4 = 0u;

    out_10 = base_4;
    uint2 loop_bound_8 = uint2(4294967295u, 4294967295u);
    bool loop_init_8 = true;
    while(true) {
        if (all(loop_bound_8 == uint2(0u, 0u))) { break; }
        loop_bound_8 -= uint2(loop_bound_8.y == 0u, 1u);
        if (!loop_init_8) {
            uint _e24 = i_4;
            i_4 = (_e24 + 1u);
        }
        loop_init_8 = false;
        uint _e5 = i_4;
        uint _e8 = bar_style_meta.override_count;
        if ((_e5 < _e8)) {
        } else {
            break;
        }
        {
            uint _e11 = i_4;
            BarStyleOverride ov = ConstructBarStyleOverride(asuint(bar_style_overrides.Load(_e11*96+0)), asuint(bar_style_overrides.Load(_e11*96+4)), asuint(bar_style_overrides.Load(_e11*96+8)), asuint(bar_style_overrides.Load(_e11*96+12)), asfloat(bar_style_overrides.Load4(_e11*96+16)), asfloat(bar_style_overrides.Load4(_e11*96+32)), asfloat(bar_style_overrides.Load4(_e11*96+48)), asfloat(bar_style_overrides.Load4(_e11*96+64)), asfloat(bar_style_overrides.Load4(_e11*96+80)));
            if ((ov.bin_index == inst_3)) {
                ResolvedBarStyle _e16 = out_10;
                const ResolvedBarStyle _e23 = apply_bar_style_slot(_e16, ConstructBarStyleSlot(ov.fill_color_premul, ov.border_color_premul, ov.params, ov.material, ov.finish));
                out_10 = _e23;
            }
        }
    }
    ResolvedBarStyle _e27 = out_10;
    const ResolvedBarStyle resolvedbarstyle_3 = _e27;
    return resolvedbarstyle_3;
}

CategoryBar category_fragment_bar(CategoryVsOut in_20)
{
    const CategoryBar categorybar_13 = ConstructCategoryBar(true, in_20.rect, in_20.radii, naga_f2u32(in_20.metrics.w), 0.0, true, in_20.wedge, in_20.arc);
    return categorybar_13;
}

float2 category_coverage(float2 p_17, CategoryBar bar_5, float band)
{
    float coverage = 0.0;
    float outline = 0.0;
    uint y = 0u;
    uint x = (uint)0;
    bool local_38 = (bool)0;
    bool local_39 = (bool)0;

    uint2 loop_bound_9 = uint2(4294967295u, 4294967295u);
    bool loop_init_9 = true;
    while(true) {
        if (all(loop_bound_9 == uint2(0u, 0u))) { break; }
        loop_bound_9 -= uint2(loop_bound_9.y == 0u, 1u);
        if (!loop_init_9) {
            uint _e62 = y;
            y = (_e62 + 1u);
        }
        loop_init_9 = false;
        uint _e9 = y;
        if ((_e9 < 2u)) {
        } else {
            break;
        }
        {
            x = 0u;
            uint2 loop_bound_10 = uint2(4294967295u, 4294967295u);
            bool loop_init_10 = true;
            while(true) {
                if (all(loop_bound_10 == uint2(0u, 0u))) { break; }
                loop_bound_10 -= uint2(loop_bound_10.y == 0u, 1u);
                if (!loop_init_10) {
                    uint _e59 = x;
                    x = (_e59 + 1u);
                }
                loop_init_10 = false;
                uint _e14 = x;
                if ((_e14 < 2u)) {
                } else {
                    break;
                }
                {
                    uint _e17 = x;
                    uint _e19 = y;
                    const float2 _e31 = category_bar_sample(((p_17 + ((float2(float(_e17), float(_e19)) + (0.5).xx) * 0.5)) - (0.5).xx), bar_5);
                    const float _e32 = category_bar_distance(_e31, bar_5);
                    float _e33 = coverage;
                    coverage = (_e33 + ((_e32 <= 0.0) ? 0.25 : 0.0));
                    float _e40 = outline;
                    if ((_e32 <= 0.0)) {
                        local_38 = (_e32 >= -(band));
                    } else {
                        local_38 = false;
                    }
                    bool _e48 = local_38;
                    if (_e48) {
                        local_39 = (band > 0.0);
                    } else {
                        local_39 = false;
                    }
                    bool _e54 = local_39;
                    outline = (_e40 + (_e54 ? 0.25 : 0.0));
                }
            }
        }
    }
    float _e65 = coverage;
    float _e66 = outline;
    return float2(_e65, _e66);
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

DataPickCandidate data_pick_invalid()
{
    uint _e4 = data_pick_query.data.y;
    const DataPickCandidate datapickcandidate = ConstructDataPickCandidate(0u, _e4, DATA_PICK_KIND_HISTOGRAM_BIN, 0u, 0u, 0u, 0.0, 0u);
    return datapickcandidate;
}

bool data_pick_finite(float v_6)
{
    return ((asuint(v_6) & 2139095040u) != 2139095040u);
}

DataPickCandidate category_pick_bar(uint row_13)
{
    bool local_40 = (bool)0;
    bool local_41 = (bool)0;

    const ResolvedBarStyle _e1 = category_geometry_style();
    const ResolvedBarStyle _e2 = resolve_bar_style(_e1, row_13);
    const CategoryBar _e3 = category_bar(row_13, _e2);
    if (!(_e3.valid)) {
        const DataPickCandidate _e6 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_1 = _e6;
        return datapickcandidate_1;
    }
    float4 _e9 = data_pick_query.cursor_ndc_t;
    const float2 _e11 = category_px(_e9.xy);
    const float _e12 = category_bar_distance(_e11, _e3);
    float distance_px = max(_e12, 0.0);
    const bool _e15 = data_pick_finite(distance_px);
    if (!(!(_e15))) {
        float _e23 = data_pick_query.limits.x;
        const bool _e24 = data_pick_finite(_e23);
        local_40 = !(_e24);
    } else {
        local_40 = true;
    }
    bool _e27 = local_40;
    if (!(_e27)) {
        float _e34 = data_pick_query.limits.x;
        local_41 = (distance_px > max(_e34, 0.0));
    } else {
        local_41 = true;
    }
    bool _e39 = local_41;
    if (_e39) {
        const DataPickCandidate _e40 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_2 = _e40;
        return datapickcandidate_2;
    }
    uint _e45 = data_pick_query.data.y;
    const DataPickCandidate datapickcandidate_3 = ConstructDataPickCandidate(1u, _e45, DATA_PICK_KIND_HISTOGRAM_BIN, row_13, 0u, 0u, distance_px, row_13);
    return datapickcandidate_3;
}

DataPickCandidate ZeroValueDataPickCandidate() {
    return (DataPickCandidate)0;
}

void figgy_zero_workgroup(uint local_index_8)
{
    if (FIGGY_EXPLICIT_WORKGROUP_ZERO) {
        data_pick_shared[min(uint(local_index_8), 63u)] = ZeroValueDataPickCandidate();
        GroupMemoryBarrierWithGroupSync();
        return;
    } else {
        return;
    }
}

uint data_pick_group(uint3 workgroup_id_7, uint3 groups_7)
{
    return (workgroup_id_7.x + (workgroup_id_7.y * groups_7.x));
}

uint data_pick_row(uint group, uint local_index_9)
{
    return ((group * DATA_PICK_WORKGROUP_SIZE) + local_index_9);
}

bool data_pick_better(DataPickCandidate candidate, DataPickCandidate incumbent)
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
    bool candidate_envelope = (candidate.index2_ == DATA_PICK_ENVELOPE);
    bool incumbent_envelope = (incumbent.index2_ == DATA_PICK_ENVELOPE);
    if ((candidate_envelope != incumbent_envelope)) {
        return candidate_envelope;
    }
    if (candidate_envelope) {
        if ((candidate.index1_ != incumbent.index1_)) {
            return (candidate.index1_ > incumbent.index1_);
        }
        return (candidate.primitive_order < incumbent.primitive_order);
    }
    return (candidate.primitive_order > incumbent.primitive_order);
}

uint naga_div(uint lhs, uint rhs) {
    return lhs / (rhs == 0u ? 1u : rhs);
}

DataPickCandidate data_pick_fold(uint local_index_10, DataPickCandidate best_8)
{
    uint stride = 32u;

    data_pick_shared[min(uint(local_index_10), 63u)] = best_8;
    GroupMemoryBarrierWithGroupSync();
    uint2 loop_bound_11 = uint2(4294967295u, 4294967295u);
    bool loop_init_11 = true;
    while(true) {
        if (all(loop_bound_11 == uint2(0u, 0u))) { break; }
        loop_bound_11 -= uint2(loop_bound_11.y == 0u, 1u);
        if (!loop_init_11) {
            uint _e22 = stride;
            stride = naga_div(_e22, 2u);
        }
        loop_init_11 = false;
        uint _e6 = stride;
        if ((_e6 > 0u)) {
        } else {
            break;
        }
        {
            uint _e9 = stride;
            if ((local_index_10 < _e9)) {
                uint _e12 = stride;
                DataPickCandidate candidate_2 = data_pick_shared[min(uint((local_index_10 + _e12)), 63u)];
                DataPickCandidate _e18 = data_pick_shared[min(uint(local_index_10), 63u)];
                const bool _e19 = data_pick_better(candidate_2, _e18);
                if (_e19) {
                    data_pick_shared[min(uint(local_index_10), 63u)] = candidate_2;
                }
            }
            GroupMemoryBarrierWithGroupSync();
        }
    }
    DataPickCandidate _e27 = data_pick_shared[0];
    const DataPickCandidate datapickcandidate_4 = _e27;
    return datapickcandidate_4;
}

void data_pick_store(uint local_index_11, uint group_1, DataPickCandidate best_9)
{
    const DataPickCandidate _e3 = data_pick_fold(local_index_11, best_9);
    if ((local_index_11 == 0u)) {
        {
            DataPickCandidate _value3 = _e3;
            data_pick_partials.Store(group_1*32+0, asuint(_value3.valid));
            data_pick_partials.Store(group_1*32+4, asuint(_value3.paint_order));
            data_pick_partials.Store(group_1*32+8, asuint(_value3.kind));
            data_pick_partials.Store(group_1*32+12, asuint(_value3.index0_));
            data_pick_partials.Store(group_1*32+16, asuint(_value3.index1_));
            data_pick_partials.Store(group_1*32+20, asuint(_value3.index2_));
            data_pick_partials.Store(group_1*32+24, asuint(_value3.distance_px));
            data_pick_partials.Store(group_1*32+28, asuint(_value3.primitive_order));
        }
        return;
    } else {
        return;
    }
}

float sketch_hash01_(uint i_5, uint seed)
{
    uint h = (uint)0;

    h = ((i_5 * 2654435769u) ^ (seed * 2246822507u));
    uint _e8 = h;
    uint _e9 = h;
    h = ((_e8 ^ (_e9 >> 16u)) * 73244475u);
    uint _e15 = h;
    uint _e16 = h;
    h = (_e15 ^ (_e16 >> 16u));
    uint _e20 = h;
    return (float(_e20) / 4294967300.0);
}

bool category_member_finite(float v_7)
{
    return ((asuint(v_7) & 2139095040u) != 2139095040u);
}

float4 category_member(float slot_a, float slot_b, uint members_in, uint member_1, float width_ratio, float gap_px)
{
    bool local_42 = (bool)0;
    bool local_43 = (bool)0;

    float members = float(max(members_in, 1u));
    float slot_5 = abs((slot_b - slot_a));
    float span_3 = (slot_5 * clamp(width_ratio, 0.0, 1.0));
    float gap_4 = max(gap_px, 0.0);
    float thickness_4 = ((span_3 - (gap_4 * (members - 1.0))) / members);
    if (!(!((thickness_4 > 0.0)))) {
        const bool _e28 = category_member_finite(slot_a);
        local_42 = !(_e28);
    } else {
        local_42 = true;
    }
    bool _e31 = local_42;
    if (!(_e31)) {
        const bool _e35 = category_member_finite(slot_b);
        local_43 = !(_e35);
    } else {
        local_43 = true;
    }
    bool _e38 = local_43;
    if (_e38) {
        return (0.0).xxxx;
    }
    float centre_11 = ((slot_a + slot_b) * 0.5);
    float cross0_1 = ((centre_11 - (span_3 * 0.5)) + (float(member_1) * (thickness_4 + gap_4)));
    return float4(1.0, cross0_1, thickness_4, centre_11);
}

float category_jitter_cross(float middle, float thickness, float offset, float jitter, uint index_1, uint seed_1, bool horizontal)
{
    const float _e7 = sketch_hash01_(index_1, seed_1);
    float spread = (((_e7 * 2.0) - 1.0) * jitter);
    float towards = (horizontal ? -(offset) : offset);
    return (middle + (((towards + spread) * thickness) * 0.5));
}

float visual_shape_radius(uint base_5, float r_3)
{
    float scale = 1.0;

    switch(base_5) {
        case 1u: {
            scale = 0.88622695;
            break;
        }
        case 2u:
        case 5u:
        case 6u:
        case 7u: {
            scale = 1.5551203;
            break;
        }
        case 3u: {
            scale = 1.2533141;
            break;
        }
        case 9u: {
            scale = 1.1491399;
            break;
        }
        case 10u: {
            scale = 1.0996361;
            break;
        }
        case 11u: {
            scale = 1.0539074;
            break;
        }
        case 12u: {
            scale = 1.4628503;
            break;
        }
        default: {
            break;
        }
    }
    float _e11 = scale;
    return (r_3 * _e11);
}

float2 rotate2_(float2 p_18, float a_2)
{
    float c_3 = cos(a_2);
    float s_16 = sin(a_2);
    return float2(((c_3 * p_18.x) - (s_16 * p_18.y)), ((s_16 * p_18.x) + (c_3 * p_18.y)));
}

float sd_segment(float2 p_19, float2 a_3, float2 b_4)
{
    float2 pa = (p_19 - a_3);
    float2 ba = (b_4 - a_3);
    float h_12 = clamp((dot(pa, ba) / max(dot(ba, ba), 1e-12)), 0.0, 1.0);
    return length((pa - (ba * h_12)));
}

float sd_box(float2 p_20, float2 b_5)
{
    float2 q_6 = (abs(p_20) - b_5);
    return (length(max(q_6, float2(0.0, 0.0))) + min(max(q_6.x, q_6.y), 0.0));
}

float2 regular_vertex(uint i_6, uint n_3, float r_4, float rot)
{
    float a_21 = (rot + (float(i_6) * (6.2831855 / float(n_3))));
    return (float2(cos(a_21), sin(a_21)) * r_4);
}

float2 star_vertex(uint i_7, float r_5)
{
    bool outer_4 = (naga_mod(i_7, 2u) == 0u);
    float rr = (outer_4 ? r_5 : (r_5 * STAR_INNER_RATIO));
    float a_22 = (MARKER_HALF_PI + ((float(i_7) * MARKER_PI) / 5.0));
    return (float2(cos(a_22), sin(a_22)) * rr);
}

float sd_regular_polygon(float2 p_21, uint n_4, float r_6, float rot_1)
{
    float min_d = 1e20;
    bool inside = false;
    float2 prev = (float2)0;
    uint i_8 = 0u;

    const float2 _e10 = regular_vertex((n_4 - 1u), n_4, r_6, rot_1);
    prev = _e10;
    uint2 loop_bound_12 = uint2(4294967295u, 4294967295u);
    bool loop_init_12 = true;
    while(true) {
        if (all(loop_bound_12 == uint2(0u, 0u))) { break; }
        loop_bound_12 -= uint2(loop_bound_12.y == 0u, 1u);
        if (!loop_init_12) {
            uint _e49 = i_8;
            i_8 = (_e49 + 1u);
        }
        loop_init_12 = false;
        uint _e14 = i_8;
        if ((_e14 < n_4)) {
        } else {
            break;
        }
        {
            uint _e16 = i_8;
            const float2 _e17 = regular_vertex(_e16, n_4, r_6, rot_1);
            float _e18 = min_d;
            float2 _e19 = prev;
            const float _e20 = sd_segment(p_21, _e19, _e17);
            min_d = min(_e18, _e20);
            float _e26 = prev.y;
            if (((_e17.y > p_21.y) != (_e26 > p_21.y))) {
                float _e31 = prev.x;
                float _e39 = prev.y;
                float x_at_y = ((((_e31 - _e17.x) * (p_21.y - _e17.y)) / (_e39 - _e17.y)) + _e17.x);
                if ((p_21.x < x_at_y)) {
                    bool _e47 = inside;
                    inside = !(_e47);
                }
            }
            prev = _e17;
        }
    }
    float _e52 = min_d;
    float _e53 = min_d;
    bool _e55 = inside;
    return (_e55 ? -(_e53) : _e52);
}

float sd_star(float2 p_22, float r_7)
{
    float min_d_1 = 1e20;
    bool inside_1 = false;
    float2 prev_1 = (float2)0;
    uint i_9 = 0u;

    const float2 _e7 = star_vertex(9u, r_7);
    prev_1 = _e7;
    uint2 loop_bound_13 = uint2(4294967295u, 4294967295u);
    bool loop_init_13 = true;
    while(true) {
        if (all(loop_bound_13 == uint2(0u, 0u))) { break; }
        loop_bound_13 -= uint2(loop_bound_13.y == 0u, 1u);
        if (!loop_init_13) {
            uint _e47 = i_9;
            i_9 = (_e47 + 1u);
        }
        loop_init_13 = false;
        uint _e11 = i_9;
        if ((_e11 < 10u)) {
        } else {
            break;
        }
        {
            uint _e14 = i_9;
            const float2 _e15 = star_vertex(_e14, r_7);
            float _e16 = min_d_1;
            float2 _e17 = prev_1;
            const float _e18 = sd_segment(p_22, _e17, _e15);
            min_d_1 = min(_e16, _e18);
            float _e24 = prev_1.y;
            if (((_e15.y > p_22.y) != (_e24 > p_22.y))) {
                float _e29 = prev_1.x;
                float _e37 = prev_1.y;
                float x_at_y_1 = ((((_e29 - _e15.x) * (p_22.y - _e15.y)) / (_e37 - _e15.y)) + _e15.x);
                if ((p_22.x < x_at_y_1)) {
                    bool _e45 = inside_1;
                    inside_1 = !(_e45);
                }
            }
            prev_1 = _e15;
        }
    }
    float _e50 = min_d_1;
    float _e51 = min_d_1;
    bool _e53 = inside_1;
    return (_e53 ? -(_e51) : _e50);
}

float sd_plus_filled(float2 p_23, float r_8)
{
    float arm = max((r_8 * 0.32), STROKE_HALF_PX);
    const float _e7 = sd_box(p_23, float2(r_8, arm));
    const float _e9 = sd_box(p_23, float2(arm, r_8));
    return min(_e7, _e9);
}

float sd_triangle(float2 p_in, float r_9)
{
    float2 p_24 = (float2)0;

    float half_w = (0.8660254 * r_9);
    p_24 = float2((abs(p_in.x) - half_w), (p_in.y + (half_w / 1.7320508)));
    float _e15 = p_24.x;
    float _e17 = p_24.y;
    if (((_e15 + (1.7320508 * _e17)) > 0.0)) {
        float _e23 = p_24.x;
        float _e25 = p_24.y;
        float _e30 = p_24.x;
        float _e33 = p_24.y;
        p_24 = (float2((_e23 - (1.7320508 * _e25)), ((-1.7320508 * _e30) - _e33)) * 0.5);
    }
    float _e39 = p_24.x;
    float _e41 = p_24.x;
    p_24.x = (_e39 - clamp(_e41, (-2.0 * half_w), 0.0));
    float2 _e47 = p_24;
    float _e51 = p_24.y;
    return (-(length(_e47)) * sign(_e51));
}

float shape_distance(uint base_6, float2 p_25, float r_10, bool filled)
{
    float d_1 = (float)0;

    switch(base_6) {
        case 0u: {
            d_1 = (length(p_25) - r_10);
            break;
        }
        case 1u: {
            d_1 = (max(abs(p_25.x), abs(p_25.y)) - r_10);
            break;
        }
        case 2u: {
            const float _e13 = sd_triangle(p_25, r_10);
            d_1 = _e13;
            break;
        }
        case 3u: {
            d_1 = ((abs(p_25.x) + abs(p_25.y)) - r_10);
            break;
        }
        case 4u: {
            if (filled) {
                const float2 _e21 = rotate2_(p_25, 0.7853982);
                const float _e22 = sd_plus_filled(_e21, r_10);
                d_1 = _e22;
            } else {
                const float _e27 = sd_segment(p_25, float2(-(r_10), -(r_10)), float2(r_10, r_10));
                const float _e32 = sd_segment(p_25, float2(-(r_10), r_10), float2(r_10, -(r_10)));
                d_1 = min(_e27, _e32);
            }
            break;
        }
        case 5u: {
            const float _e35 = sd_triangle(-(p_25), r_10);
            d_1 = _e35;
            break;
        }
        case 6u: {
            const float2 _e37 = rotate2_(p_25, -1.5707964);
            const float _e38 = sd_triangle(_e37, r_10);
            d_1 = _e38;
            break;
        }
        case 7u: {
            const float2 _e40 = rotate2_(p_25, MARKER_HALF_PI);
            const float _e41 = sd_triangle(_e40, r_10);
            d_1 = _e41;
            break;
        }
        case 8u: {
            if (filled) {
                const float _e42 = sd_plus_filled(p_25, r_10);
                d_1 = _e42;
            } else {
                const float _e48 = sd_segment(p_25, float2(-(r_10), 0.0), float2(r_10, 0.0));
                const float _e54 = sd_segment(p_25, float2(0.0, -(r_10)), float2(0.0, r_10));
                d_1 = min(_e48, _e54);
            }
            break;
        }
        case 9u: {
            const float _e58 = sd_regular_polygon(p_25, 5u, r_10, MARKER_HALF_PI);
            d_1 = _e58;
            break;
        }
        case 10u: {
            const float _e61 = sd_regular_polygon(p_25, 6u, r_10, MARKER_HALF_PI);
            d_1 = _e61;
            break;
        }
        case 11u: {
            const float _e64 = sd_regular_polygon(p_25, 8u, r_10, MARKER_HALF_PI);
            d_1 = _e64;
            break;
        }
        default: {
            const float _e65 = sd_star(p_25, r_10);
            d_1 = _e65;
            break;
        }
    }
    float _e66 = d_1;
    return _e66;
}

float marker_edge(float d_2, bool filled_1)
{
    return (filled_1 ? d_2 : (abs(d_2) - STROKE_HALF_PX));
}

DataPoint ConstructDataPoint(float2 arg0, float2 arg1) {
    DataPoint ret = (DataPoint)0;
    ret.x = arg0;
    ret.y = arg1;
    return ret;
}

DataPoint select_point(DataPoint b_6, DataPoint a_4, bool pick_a)
{
    const DataPoint datapoint = ConstructDataPoint((pick_a ? a_4.x : b_6.x), (pick_a ? a_4.y : b_6.y));
    return datapoint;
}

ErrorBarCorner ConstructErrorBarCorner(bool arg0, float arg1) {
    ErrorBarCorner ret = (ErrorBarCorner)0;
    ret.at_a = arg0;
    ret.side = arg1;
    return ret;
}

ErrorBarCorner errorbar_corner(uint vi_15)
{
    uint corner_map_2[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    uint corner_1 = corner_map_2[min(uint(naga_mod(vi_15, 6u)), 5u)];
    const ErrorBarCorner errorbarcorner = ConstructErrorBarCorner((corner_1 < 2u), (((corner_1 & 1u) == 0u) ? -1.0 : 1.0));
    return errorbarcorner;
}

float2 errorbar_corner_ndc(Transform t_3, ErrorBarSegment g, bool at_a, float across_px)
{
    const DataPoint _e6 = select_point(g.b, g.a, at_a);
    float2 end_px = (at_a ? g.a_px : g.b_px);
    float2 offset_px = (end_px + (g.perp * across_px));
    const float2 _e15 = data_to_ndc(t_3, _e6.x, _e6.y);
    return (_e15 + (offset_px * t_3.pixel_to_ndc));
}

uint box_lane(uint k_8)
{
    uint _e3 = asuint(category_lanes.Load(k_8*4));
    return _e3;
}

BoxValue ConstructBoxValue(float2 arg0, bool arg1) {
    BoxValue ret = (BoxValue)0;
    ret.pair = arg0;
    ret.ok = arg1;
    return ret;
}

BoxValue box_value(uint k_9, uint row_14)
{
    const uint _e2 = box_lane(k_9);
    if ((_e2 == BOX_LANE_ABSENT)) {
        const BoxValue boxvalue = ConstructBoxValue((0.0).xx, false);
        return boxvalue;
    }
    const float2 _e9 = category_pair(_e2, row_14);
    const bool _e10 = category_finite(_e9);
    const BoxValue boxvalue_1 = ConstructBoxValue(_e9, _e10);
    return boxvalue_1;
}

float box_sum(float2 v_8)
{
    return (v_8.x + v_8.y);
}

float2 box_pair_min(float2 a_5, float2 b_7)
{
    const float _e2 = box_sum(a_5);
    const float _e3 = box_sum(b_7);
    return ((_e2 <= _e3) ? a_5 : b_7);
}

float2 box_pair_max(float2 a_6, float2 b_8)
{
    const float _e2 = box_sum(a_6);
    const float _e3 = box_sum(b_8);
    return ((_e2 >= _e3) ? a_6 : b_8);
}

BoxStats box_stats(uint row_15)
{
    BoxStats s_4 = (BoxStats)0;
    bool local_44 = (bool)0;
    bool local_45 = (bool)0;
    bool local_46 = (bool)0;
    bool local_47 = (bool)0;
    bool local_48 = (bool)0;
    bool local_49 = (bool)0;

    s_4.valid = false;
    uint _e6 = category_params.count;
    if ((row_15 >= _e6)) {
        BoxStats _e8 = s_4;
        const BoxStats boxstats = _e8;
        return boxstats;
    }
    const BoxValue _e10 = box_value(BOX_FIELD_MEDIAN, row_15);
    const BoxValue _e12 = box_value(BOX_FIELD_Q1_, row_15);
    const BoxValue _e14 = box_value(BOX_FIELD_Q3_, row_15);
    const BoxValue _e16 = box_value(BOX_FIELD_WHISKER_LOW, row_15);
    const BoxValue _e18 = box_value(BOX_FIELD_WHISKER_HIGH, row_15);
    uint _e22 = category_params.positions;
    const float2 _e23 = category_pair(_e22, row_15);
    s_4.position = _e23;
    if (_e10.ok) {
        local_44 = _e12.ok;
    } else {
        local_44 = false;
    }
    bool _e29 = local_44;
    if (_e29) {
        local_45 = _e14.ok;
    } else {
        local_45 = false;
    }
    bool _e34 = local_45;
    if (_e34) {
        local_46 = _e16.ok;
    } else {
        local_46 = false;
    }
    bool _e39 = local_46;
    if (_e39) {
        local_47 = _e18.ok;
    } else {
        local_47 = false;
    }
    bool _e44 = local_47;
    if (!(!(_e44))) {
        float2 _e50 = s_4.position;
        const bool _e51 = category_finite(_e50);
        local_48 = !(_e51);
    } else {
        local_48 = true;
    }
    bool _e54 = local_48;
    if (_e54) {
        BoxStats _e55 = s_4;
        const BoxStats boxstats_1 = _e55;
        return boxstats_1;
    }
    s_4.valid = true;
    const float2 _e61 = box_pair_min(_e12.pair, _e14.pair);
    s_4.q_low = _e61;
    const float2 _e65 = box_pair_max(_e12.pair, _e14.pair);
    s_4.q_high = _e65;
    float2 _e69 = s_4.q_low;
    const float2 _e70 = box_pair_max(_e10.pair, _e69);
    float2 _e72 = s_4.q_high;
    const float2 _e73 = box_pair_min(_e70, _e72);
    s_4.median = _e73;
    float2 _e77 = s_4.q_low;
    const float2 _e78 = box_pair_min(_e16.pair, _e77);
    s_4.low = _e78;
    float2 _e82 = s_4.q_high;
    const float2 _e83 = box_pair_max(_e18.pair, _e82);
    s_4.high = _e83;
    const BoxValue _e85 = box_value(BOX_FIELD_MEAN, row_15);
    s_4.mean = _e85.pair;
    s_4.has_mean = _e85.ok;
    const BoxValue _e91 = box_value(BOX_FIELD_CI_LOW, row_15);
    const BoxValue _e93 = box_value(BOX_FIELD_CI_HIGH, row_15);
    const float2 _e97 = box_pair_min(_e91.pair, _e93.pair);
    s_4.ci_low = _e97;
    const float2 _e101 = box_pair_max(_e91.pair, _e93.pair);
    s_4.ci_high = _e101;
    if (_e91.ok) {
        local_49 = _e93.ok;
    } else {
        local_49 = false;
    }
    bool _e108 = local_49;
    s_4.has_ci = _e108;
    BoxStats _e109 = s_4;
    const BoxStats boxstats_2 = _e109;
    return boxstats_2;
}

float box_along(float2 position_2, float2 v_9)
{
    uint _e4 = category_params.horizontal;
    bool horizontal_11 = (_e4 != 0u);
    Transform _e8 = transform;
    const float2 _e11 = data_to_ndc(_e8, (horizontal_11 ? v_9 : position_2), (horizontal_11 ? position_2 : v_9));
    const float2 _e12 = category_px(_e11);
    return (horizontal_11 ? _e12.x : _e12.y);
}

BoxLayout box_narrowed(BoxLayout slot_1)
{
    BoxLayout place = (BoxLayout)0;
    bool local_50 = (bool)0;

    place = slot_1;
    const uint _e3 = box_lane(BOX_LANE_BOX_WIDTH);
    float share = asfloat(_e3);
    if (!((share > 0.0))) {
        place.valid = false;
        BoxLayout _e10 = place;
        const BoxLayout boxlayout = _e10;
        return boxlayout;
    }
    bool _e12 = place.valid;
    if (_e12) {
        local_50 = (share < 1.0);
    } else {
        local_50 = false;
    }
    bool _e18 = local_50;
    if (_e18) {
        float _e20 = place.thickness;
        float half_3 = ((_e20 * share) * 0.5);
        float _e26 = place.middle;
        place.cross0_ = (_e26 - half_3);
        float _e30 = place.middle;
        place.cross1_ = (_e30 + half_3);
        place.thickness = (half_3 * 2.0);
    }
    BoxLayout _e35 = place;
    const BoxLayout boxlayout_1 = _e35;
    return boxlayout_1;
}

BoxLayout box_slot(float2 position_3, float2 at, ResolvedBarStyle resolved_3)
{
    BoxLayout out_11 = (BoxLayout)0;
    float2 slot_2 = (0.0).xx;
    uint k_10 = 0u;

    Transform tf_1 = transform;
    out_11.valid = false;
    uint _e10 = category_params.horizontal;
    bool horizontal_12 = (_e10 != 0u);
    uint2 loop_bound_14 = uint2(4294967295u, 4294967295u);
    bool loop_init_14 = true;
    while(true) {
        if (all(loop_bound_14 == uint2(0u, 0u))) { break; }
        loop_bound_14 -= uint2(loop_bound_14.y == 0u, 1u);
        if (!loop_init_14) {
            uint _e37 = k_10;
            k_10 = (_e37 + 1u);
        }
        loop_init_14 = false;
        uint _e18 = k_10;
        if ((_e18 < 2u)) {
        } else {
            break;
        }
        {
            uint _e21 = k_10;
            const float2 _e27 = category_slot_edge(position_3, ((_e21 == 1u) ? 1.0 : -1.0));
            const float2 _e30 = data_to_ndc(tf_1, (horizontal_12 ? at : _e27), (horizontal_12 ? _e27 : at));
            const float2 _e31 = category_px(_e30);
            uint _e32 = k_10;
            slot_2[min(uint(_e32), 1u)] = (horizontal_12 ? _e31.y : _e31.x);
        }
    }
    float slot_a_2 = slot_2.x;
    float slot_b_2 = slot_2.y;
    uint _e46 = category_params.members;
    uint _e49 = category_params.member;
    const float4 _e52 = category_member(slot_a_2, slot_b_2, _e46, _e49, resolved_3.width_ratio, resolved_3.gap_px);
    if ((_e52.x < 0.5)) {
        BoxLayout _e56 = out_11;
        const BoxLayout boxlayout_2 = _e56;
        return boxlayout_2;
    }
    float thickness_5 = _e52.z;
    out_11.cross0_ = _e52.y;
    float _e62 = out_11.cross0_;
    out_11.cross1_ = (_e62 + thickness_5);
    float _e66 = out_11.cross0_;
    out_11.middle = (_e66 + (thickness_5 * 0.5));
    float _e72 = out_11.middle;
    out_11.offset = (_e72 - _e52.w);
    out_11.thickness = thickness_5;
    out_11.valid = true;
    BoxLayout _e78 = out_11;
    const BoxLayout boxlayout_3 = _e78;
    return boxlayout_3;
}

BoxLayout box_layout(BoxStats s_5, ResolvedBarStyle resolved_4)
{
    const BoxLayout _e4 = box_slot(s_5.position, s_5.q_low, resolved_4);
    const BoxLayout _e5 = box_narrowed(_e4);
    const BoxLayout boxlayout_4 = _e5;
    return boxlayout_4;
}

float4 box_rect(float cross0_, float cross1_, float along0_, float along1_)
{
    float a_23 = min(along0_, along1_);
    float b_22 = max(along0_, along1_);
    uint _e8 = category_params.horizontal;
    if ((_e8 != 0u)) {
        return float4(a_23, cross0_, b_22, cross1_);
    }
    return float4(cross0_, a_23, cross1_, b_22);
}

float2 box_point(float cross_, float along)
{
    uint _e6 = category_params.horizontal;
    return ((_e6 != 0u) ? float2(along, cross_) : float2(cross_, along));
}

ResolvedBarStyle box_empty_style()
{
    const ResolvedBarStyle resolvedbarstyle_4 = ConstructResolvedBarStyle((0.0).xxxx, (0.0).xxxx, 0.0, 0.0, 0.0, (0.0).xxxx, (0.0).xxxx);
    return resolvedbarstyle_4;
}

ResolvedBarStyle box_part_style(ResolvedBarStyle base_7, uint part, uint row_16)
{
    ResolvedBarStyle out_12 = (ResolvedBarStyle)0;

    out_12 = base_7;
    uint _e6 = bar_style_meta.style_count;
    if ((part < _e6)) {
        ResolvedBarStyle _e8 = out_12;
        BarStyleSlot _e11 = ConstructBarStyleSlot(asfloat(bar_style_slots.Load4(part*80+0)), asfloat(bar_style_slots.Load4(part*80+16)), asfloat(bar_style_slots.Load4(part*80+32)), asfloat(bar_style_slots.Load4(part*80+48)), asfloat(bar_style_slots.Load4(part*80+64)));
        const ResolvedBarStyle _e12 = apply_bar_style_slot(_e8, _e11);
        out_12 = _e12;
    }
    ResolvedBarStyle _e13 = out_12;
    const ResolvedBarStyle _e17 = resolve_bar_style(_e13, ((row_16 * BOX_PLOT_PARTS) + part));
    const ResolvedBarStyle resolvedbarstyle_5 = _e17;
    return resolvedbarstyle_5;
}

ResolvedBarStyle box_body_style(ResolvedBarStyle base_8, uint row_17)
{
    const ResolvedBarStyle _e3 = box_part_style(base_8, BOX_PART_BODY, row_17);
    const ResolvedBarStyle resolvedbarstyle_6 = _e3;
    return resolvedbarstyle_6;
}

ResolvedBarStyle box_strokes_style(uint row_18)
{
    const ResolvedBarStyle _e1 = box_empty_style();
    const ResolvedBarStyle _e3 = box_part_style(_e1, BOX_PART_STROKES, row_18);
    const ResolvedBarStyle resolvedbarstyle_7 = _e3;
    return resolvedbarstyle_7;
}

ResolvedBarStyle box_markers_style(uint row_19)
{
    const ResolvedBarStyle _e1 = box_empty_style();
    const ResolvedBarStyle _e3 = box_part_style(_e1, BOX_PART_MARKERS, row_19);
    const ResolvedBarStyle resolvedbarstyle_8 = _e3;
    return resolvedbarstyle_8;
}

BoxBody box_body(BoxStats s_6, BoxLayout place_1, ResolvedBarStyle resolved_5)
{
    BoxBody out_13 = (BoxBody)0;
    bool local_51 = (bool)0;
    bool local_52 = (bool)0;
    bool local_53 = (bool)0;
    bool local_54 = (bool)0;
    bool local_55 = (bool)0;

    out_13.valid = false;
    const float _e8 = box_along(s_6.position, s_6.q_low);
    const float _e11 = box_along(s_6.position, s_6.q_high);
    const bool _e12 = bar_finite(_e8);
    if (!(!(_e12))) {
        const bool _e17 = bar_finite(_e11);
        local_51 = !(_e17);
    } else {
        local_51 = true;
    }
    bool _e20 = local_51;
    if (!(_e20)) {
        local_52 = (_e8 == _e11);
    } else {
        local_52 = true;
    }
    bool _e26 = local_52;
    if (_e26) {
        BoxBody _e27 = out_13;
        const BoxBody boxbody = _e27;
        return boxbody;
    }
    const float4 _e31 = box_rect(place_1.cross0_, place_1.cross1_, _e8, _e11);
    out_13.rect = _e31;
    float extent_1 = abs((_e11 - _e8));
    float r_21 = min(min(max(resolved_5.finish.x, 0.0), (place_1.thickness * 0.5)), (extent_1 * 0.5));
    out_13.radii = (r_21).xxxx;
    out_13.notch = (0.0).xxxx;
    float4 _e52 = out_13.rect;
    out_13.quad = _e52;
    float depth = (clamp(resolved_5.finish.z, 0.0, 0.5) * place_1.thickness);
    if ((depth > 0.0)) {
        local_53 = s_6.has_ci;
    } else {
        local_53 = false;
    }
    bool _e66 = local_53;
    if (_e66) {
        const float _e69 = box_along(s_6.position, s_6.ci_low);
        const float _e72 = box_along(s_6.position, s_6.ci_high);
        const float _e75 = box_along(s_6.position, s_6.median);
        const bool _e76 = bar_finite(_e69);
        if (_e76) {
            const bool _e79 = bar_finite(_e72);
            local_54 = _e79;
        } else {
            local_54 = false;
        }
        bool _e81 = local_54;
        if (_e81) {
            const bool _e84 = bar_finite(_e75);
            local_55 = _e84;
        } else {
            local_55 = false;
        }
        bool _e86 = local_55;
        if (_e86) {
            out_13.notch = float4(min(_e69, _e72), _e75, max(_e69, _e72), depth);
            float _e97 = out_13.notch.x;
            float _e102 = out_13.notch.z;
            const float4 _e104 = box_rect(place_1.cross0_, place_1.cross1_, min(min(_e8, _e11), _e97), max(max(_e8, _e11), _e102));
            out_13.quad = _e104;
        }
    }
    out_13.valid = true;
    BoxBody _e107 = out_13;
    const BoxBody boxbody_1 = _e107;
    return boxbody_1;
}

typedef float2 ret_Constructarray10_float2_[10];
ret_Constructarray10_float2_ Constructarray10_float2_(float2 arg0, float2 arg1, float2 arg2, float2 arg3, float2 arg4, float2 arg5, float2 arg6, float2 arg7, float2 arg8, float2 arg9) {
    float2 ret[10] = { arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9 };
    return ret;
}

float box_body_distance(float2 p_26, BoxBody body)
{
    bool inside_2 = false;
    float distance_ = 1e30;
    uint i_10 = 0u;

    if ((body.notch.w > 0.0)) {
        uint _e8 = category_params.horizontal;
        bool horizontal_13 = (_e8 != 0u);
        float2 point_ = (horizontal_13 ? p_26.yx : p_26);
        float4 r4_ = (horizontal_13 ? body.rect.yxwz : body.rect);
        float l_3 = r4_.x;
        float a_24 = r4_.y;
        float r_22 = r4_.z;
        float z_2 = r4_.w;
        float low = body.notch.x;
        float mid = body.notch.y;
        float high = body.notch.z;
        float depth_1 = body.notch.w;
        float2 vertices_[10] = Constructarray10_float2_(float2(l_3, a_24), float2(r_22, a_24), float2(r_22, low), float2((r_22 - depth_1), mid), float2(r_22, high), float2(r_22, z_2), float2(l_3, z_2), float2(l_3, high), float2((l_3 + depth_1), mid), float2(l_3, low));
        uint2 loop_bound_15 = uint2(4294967295u, 4294967295u);
        bool loop_init_15 = true;
        while(true) {
            if (all(loop_bound_15 == uint2(0u, 0u))) { break; }
            loop_bound_15 -= uint2(loop_bound_15.y == 0u, 1u);
            if (!loop_init_15) {
                uint _e94 = i_10;
                i_10 = (_e94 + 1u);
            }
            loop_init_15 = false;
            uint _e48 = i_10;
            if ((_e48 < 10u)) {
            } else {
                break;
            }
            {
                uint _e51 = i_10;
                float2 va = vertices_[min(uint(_e51), 9u)];
                uint _e53 = i_10;
                float2 vb = vertices_[min(uint(naga_mod((_e53 + 1u), 10u)), 9u)];
                float2 edge = (vb - va);
                float2 q_7 = (point_ - va);
                float t_9 = clamp((dot(q_7, edge) / max(dot(edge, edge), 1e-20)), 0.0, 1.0);
                float _e69 = distance_;
                distance_ = min(_e69, length((q_7 - (edge * t_9))));
                if (((va.y > point_.y) != (vb.y > point_.y))) {
                    if ((point_.x < (va.x + (((point_.y - va.y) * edge.x) / edge.y)))) {
                        bool _e92 = inside_2;
                        inside_2 = !(_e92);
                    }
                }
            }
        }
        float _e97 = distance_;
        float _e98 = distance_;
        bool _e100 = inside_2;
        return (_e100 ? -(_e98) : _e97);
    }
    Bar shape_2 = ConstructBar(body.rect, body.radii, (0.0).xxxx, ConstructMaterial((0.0).xxxx, (0.0).xxxx), (0.0).xxxx, (0.0).xxxx, (0.0).xxxx);
    const float _e118 = sdf(p_26, shape_2);
    return _e118;
}

float2 box_body_coverage(float2 p_27, BoxBody body_1, float band_1)
{
    float coverage_1 = 0.0;
    float outline_1 = 0.0;
    uint y_1 = 0u;
    uint x_1 = (uint)0;
    bool local_56 = (bool)0;
    bool local_57 = (bool)0;

    uint2 loop_bound_16 = uint2(4294967295u, 4294967295u);
    bool loop_init_16 = true;
    while(true) {
        if (all(loop_bound_16 == uint2(0u, 0u))) { break; }
        loop_bound_16 -= uint2(loop_bound_16.y == 0u, 1u);
        if (!loop_init_16) {
            uint _e61 = y_1;
            y_1 = (_e61 + 1u);
        }
        loop_init_16 = false;
        uint _e9 = y_1;
        if ((_e9 < 2u)) {
        } else {
            break;
        }
        {
            x_1 = 0u;
            uint2 loop_bound_17 = uint2(4294967295u, 4294967295u);
            bool loop_init_17 = true;
            while(true) {
                if (all(loop_bound_17 == uint2(0u, 0u))) { break; }
                loop_bound_17 -= uint2(loop_bound_17.y == 0u, 1u);
                if (!loop_init_17) {
                    uint _e58 = x_1;
                    x_1 = (_e58 + 1u);
                }
                loop_init_17 = false;
                uint _e14 = x_1;
                if ((_e14 < 2u)) {
                } else {
                    break;
                }
                {
                    uint _e17 = x_1;
                    uint _e19 = y_1;
                    const float _e31 = box_body_distance(((p_27 + ((float2(float(_e17), float(_e19)) + (0.5).xx) * 0.5)) - (0.5).xx), body_1);
                    float _e32 = coverage_1;
                    coverage_1 = (_e32 + ((_e31 <= 0.0) ? 0.25 : 0.0));
                    float _e39 = outline_1;
                    if ((_e31 <= 0.0)) {
                        local_56 = (_e31 >= -(band_1));
                    } else {
                        local_56 = false;
                    }
                    bool _e47 = local_56;
                    if (_e47) {
                        local_57 = (band_1 > 0.0);
                    } else {
                        local_57 = false;
                    }
                    bool _e53 = local_57;
                    outline_1 = (_e39 + (_e53 ? 0.25 : 0.0));
                }
            }
        }
    }
    float _e64 = coverage_1;
    float _e65 = outline_1;
    return float2(_e64, _e65);
}

ErrorBarSegment ConstructErrorBarSegment(DataPoint arg0, DataPoint arg1, float2 arg2, float2 arg3, float2 arg4, float arg5) {
    ErrorBarSegment ret = (ErrorBarSegment)0;
    ret.a = arg0;
    ret.b = arg1;
    ret.a_px = arg2;
    ret.b_px = arg3;
    ret.perp = arg4;
    ret.half_stroke = arg5;
    return ret;
}

BoxStroke box_stroke(uint quad_1, BoxStats s_7, BoxLayout place_2, BoxBody body_2, ResolvedBarStyle strokes)
{
    BoxStroke out_14 = (BoxStroke)0;
    float2 a_7 = (float2)0;
    float2 b_9 = (float2)0;
    float cap_half = 0.0;
    float half_ = (float)0;
    bool cap = false;
    bool local_58 = (bool)0;
    bool local_59 = (bool)0;
    bool local_60 = (bool)0;
    bool local_61 = (bool)0;
    DataPoint point_a = (DataPoint)0;
    DataPoint point_b = (DataPoint)0;

    out_14.enabled = false;
    uint _e10 = category_params.horizontal;
    bool horizontal_14 = (_e10 != 0u);
    float2 across_3 = (horizontal_14 ? float2(0.0, -1.0) : float2(1.0, 0.0));
    float2 along_5 = (horizontal_14 ? float2(1.0, 0.0) : float2(0.0, 1.0));
    float2 offset_1 = (across_3 * place_2.offset);
    float whisker_half = (max(strokes.gap_px, 0.0) * 0.5);
    float median_half = (max(strokes.border_width_px, 0.0) * 0.5);
    a_7 = s_7.low;
    b_9 = s_7.q_low;
    half_ = whisker_half;
    if ((quad_1 == BOX_QUAD_LOW_STEM)) {
        if ((whisker_half > 0.0)) {
            const float _e56 = box_sum(s_7.low);
            const float _e58 = box_sum(s_7.q_low);
            local_58 = (_e56 < _e58);
        } else {
            local_58 = false;
        }
        bool _e61 = local_58;
        out_14.enabled = _e61;
    } else {
        if ((quad_1 == BOX_QUAD_HIGH_STEM)) {
            a_7 = s_7.q_high;
            b_9 = s_7.high;
            if ((whisker_half > 0.0)) {
                const float _e72 = box_sum(s_7.high);
                const float _e74 = box_sum(s_7.q_high);
                local_59 = (_e72 > _e74);
            } else {
                local_59 = false;
            }
            bool _e77 = local_59;
            out_14.enabled = _e77;
        } else {
            if (!((quad_1 == BOX_QUAD_LOW_CAP))) {
                local_60 = (quad_1 == BOX_QUAD_HIGH_CAP);
            } else {
                local_60 = true;
            }
            bool _e86 = local_60;
            if (_e86) {
                a_7 = ((quad_1 == BOX_QUAD_LOW_CAP) ? s_7.low : s_7.high);
                float2 _e92 = a_7;
                b_9 = _e92;
                cap = true;
                cap_half = ((place_2.thickness * clamp(strokes.width_ratio, 0.0, 1.0)) * 0.5);
                if ((whisker_half > 0.0)) {
                    float _e107 = cap_half;
                    local_61 = (_e107 > 0.0);
                } else {
                    local_61 = false;
                }
                bool _e111 = local_61;
                out_14.enabled = _e111;
            } else {
                a_7 = s_7.median;
                float2 _e113 = a_7;
                b_9 = _e113;
                cap = true;
                half_ = median_half;
                cap_half = max(((place_2.thickness * 0.5) - (body_2.valid ? body_2.notch.w : 0.0)), 0.0);
                out_14.enabled = (median_half > 0.0);
            }
        }
    }
    float2 _e130 = a_7;
    point_a = ConstructDataPoint(s_7.position, _e130);
    float2 _e134 = b_9;
    point_b = ConstructDataPoint(s_7.position, _e134);
    if (horizontal_14) {
        float2 _e137 = a_7;
        point_a = ConstructDataPoint(_e137, s_7.position);
        float2 _e140 = b_9;
        point_b = ConstructDataPoint(_e140, s_7.position);
    }
    DataPoint _e144 = point_a;
    DataPoint _e145 = point_b;
    float _e148 = cap_half;
    bool _e150 = cap;
    float _e155 = cap_half;
    bool _e157 = cap;
    bool _e160 = cap;
    float _e162 = half_;
    out_14.segment = ConstructErrorBarSegment(_e144, _e145, (offset_1 - (_e150 ? (across_3 * _e148) : (0.0).xx)), (offset_1 + (_e157 ? (across_3 * _e155) : (0.0).xx)), (_e160 ? along_5 : across_3), _e162);
    BoxStroke _e164 = out_14;
    const BoxStroke boxstroke = _e164;
    return boxstroke;
}

float4 box_stroke_rect(BoxStroke stroke)
{
    Transform tf_2 = transform;
    ErrorBarSegment g_3 = stroke.segment;
    const float2 _e7 = errorbar_corner_ndc(tf_2, g_3, true, -(g_3.half_stroke));
    const float2 _e8 = category_px(_e7);
    const float2 _e11 = errorbar_corner_ndc(tf_2, g_3, false, g_3.half_stroke);
    const float2 _e12 = category_px(_e11);
    return float4(min(_e8, _e12), max(_e8, _e12));
}

float box_rect_distance(float2 p_28, float4 rect_1)
{
    float2 half_4 = ((rect_1.zw - rect_1.xy) * 0.5);
    float2 q_8 = (abs((p_28 - ((rect_1.xy + rect_1.zw) * 0.5))) - half_4);
    return length(max(q_8, (0.0).xx));
}

BoxMarker box_marker_at(BoxStats s_8, BoxLayout place_3, float2 v_10, float radius, uint shape, bool filled_2)
{
    BoxMarker out_15 = (BoxMarker)0;
    bool local_62 = (bool)0;

    const float _e8 = box_along(s_8.position, v_10);
    if ((radius > 0.0)) {
        const bool _e14 = bar_finite(_e8);
        local_62 = _e14;
    } else {
        local_62 = false;
    }
    bool _e16 = local_62;
    out_15.valid = _e16;
    const float2 _e19 = box_point(place_3.middle, _e8);
    out_15.centre = _e19;
    out_15.radius = radius;
    out_15.shape = shape;
    out_15.filled = filled_2;
    BoxMarker _e23 = out_15;
    const BoxMarker boxmarker = _e23;
    return boxmarker;
}

BoxMarker box_mean(BoxStats s_9, BoxLayout place_4, ResolvedBarStyle markers)
{
    BoxMarker out_16 = (BoxMarker)0;
    bool local_63 = (bool)0;

    const BoxMarker _e12 = box_marker_at(s_9, place_4, s_9.mean, (max(markers.material.x, 0.0) * 0.5), BOX_MARKER_DIAMOND, true);
    out_16 = _e12;
    bool _e16 = out_16.valid;
    if (_e16) {
        local_63 = s_9.has_mean;
    } else {
        local_63 = false;
    }
    bool _e21 = local_63;
    out_16.valid = _e21;
    BoxMarker _e22 = out_16;
    const BoxMarker boxmarker_1 = _e22;
    return boxmarker_1;
}

uint box_ragged_offset(uint base_9, uint index_2)
{
    float _e7 = asfloat(category_pool.Load((base_9 + (index_2 * 2u))*4));
    return asuint(_e7);
}

uint2 box_outlier_range(uint row_20)
{
    bool local_64 = (bool)0;
    bool local_65 = (bool)0;

    const uint _e2 = box_lane(BOX_LANE_OUTLIER_VALUES);
    const uint _e4 = box_lane(BOX_LANE_OUTLIER_OFFSETS);
    if (!((_e2 == BOX_LANE_ABSENT))) {
        local_64 = (_e4 == BOX_LANE_ABSENT);
    } else {
        local_64 = true;
    }
    bool _e13 = local_64;
    if (!(_e13)) {
        const uint _e18 = box_lane(BOX_LANE_OUTLIER_GROUPS);
        local_65 = (row_20 >= _e18);
    } else {
        local_65 = true;
    }
    bool _e21 = local_65;
    if (_e21) {
        return (0u).xx;
    }
    const uint _e24 = box_ragged_offset(_e4, row_20);
    const uint _e27 = box_ragged_offset(_e4, (row_20 + 1u));
    return uint2(_e24, ((_e27 > _e24) ? (_e27 - _e24) : 0u));
}

BoxMarker box_outlier(BoxStats s_10, BoxLayout place_5, ResolvedBarStyle markers_1, uint row_21, uint k_11)
{
    BoxMarker out_17 = (BoxMarker)0;

    out_17.valid = false;
    const uint2 _e8 = box_outlier_range(row_21);
    if ((k_11 >= _e8.y)) {
        BoxMarker _e11 = out_17;
        const BoxMarker boxmarker_2 = _e11;
        return boxmarker_2;
    }
    const uint _e13 = box_lane(BOX_LANE_OUTLIER_VALUES);
    const float2 _e16 = category_pair(_e13, (_e8.x + k_11));
    const bool _e17 = category_finite(_e16);
    if (!(_e17)) {
        BoxMarker _e19 = out_17;
        const BoxMarker boxmarker_3 = _e19;
        return boxmarker_3;
    }
    uint shape_3 = ((markers_1.material.z > 0.5) ? BOX_MARKER_SQUARE : BOX_MARKER_CIRCLE);
    const BoxMarker _e37 = box_marker_at(s_10, place_5, _e16, (max(markers_1.material.y, 0.0) * 0.5), shape_3, (markers_1.material.w > 0.5));
    const BoxMarker boxmarker_4 = _e37;
    return boxmarker_4;
}

float box_marker_distance(float2 p_29, BoxMarker m_3)
{
    const float _e7 = shape_distance(m_3.shape, (p_29 - m_3.centre), m_3.radius, m_3.filled);
    const float _e9 = marker_edge(_e7, m_3.filled);
    return max(_e9, 0.0);
}

BoxVsOut box_vs_empty()
{
    BoxVsOut out_18 = (BoxVsOut)0;

    out_18.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_18.local = (0.0).xx;
    out_18.rect = (0.0).xxxx;
    out_18.radii = (0.0).xxxx;
    out_18.fill = (0.0).xxxx;
    out_18.outline_color = (0.0).xxxx;
    out_18.material = (0.0).xxxx;
    out_18.metrics = (0.0).xxxx;
    out_18.notch = (0.0).xxxx;
    out_18.draws = BOX_DRAW_STROKE;
    BoxVsOut _e33 = out_18;
    const BoxVsOut boxvsout = _e33;
    return boxvsout;
}

float2 box_quad_corner(uint vi_16, float4 rect_2, float margin)
{
    uint corner_map_3[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    uint corner_2 = corner_map_3[min(uint(naga_mod(vi_16, 6u)), 5u)];
    float2 lo_7 = (rect_2.xy - (margin).xx);
    float2 hi_7 = (rect_2.zw + (margin).xx);
    return float2((((corner_2 & 1u) != 0u) ? hi_7.x : lo_7.x), ((corner_2 >= 2u) ? hi_7.y : lo_7.y));
}

float4 box_px_to_clip(float2 p_30)
{
    float _e5 = transform.pixel_to_ndc.x;
    float _e13 = transform.pixel_to_ndc.y;
    return float4(((p_30.x * _e5) - 1.0), (1.0 - (p_30.y * _e13)), 0.0, 1.0);
}

BoxVsOut box_body_vertex(uint vi_17, uint row_22, BoxStats s_11, BoxLayout place_6, BoxBody body_3, ResolvedBarStyle resolved_6)
{
    BoxVsOut out_19 = (BoxVsOut)0;

    const BoxVsOut _e6 = box_vs_empty();
    out_19 = _e6;
    out_19.draws = BOX_DRAW_BODY;
    out_19.rect = body_3.rect;
    out_19.radii = body_3.radii;
    out_19.notch = body_3.notch;
    out_19.fill = resolved_6.fill_color_premul;
    out_19.outline_color = resolved_6.border_color_premul;
    out_19.material = resolved_6.material;
    uint _e24 = category_params.seed;
    uint seed_3 = naga_mod((_e24 ^ (row_22 * 2654435761u)), 4096u);
    out_19.metrics = float4(resolved_6.border_width_px, resolved_6.finish.y, float(seed_3), 0.0);
    if (!(body_3.valid)) {
        BoxVsOut _e39 = out_19;
        const BoxVsOut boxvsout_1 = _e39;
        return boxvsout_1;
    }
    const float2 _e42 = box_quad_corner(vi_17, body_3.quad, 1.0);
    out_19.local = _e42;
    const float4 _e45 = box_px_to_clip(_e42);
    out_19.pos = _e45;
    BoxVsOut _e46 = out_19;
    const BoxVsOut boxvsout_2 = _e46;
    return boxvsout_2;
}

BoxVsOut box_marker_vertex(uint vi_18, BoxMarker m_4, float4 color_2)
{
    BoxVsOut out_20 = (BoxVsOut)0;

    const BoxVsOut _e3 = box_vs_empty();
    out_20 = _e3;
    out_20.draws = BOX_DRAW_MARKER;
    out_20.rect = float4(m_4.centre, m_4.radius, float(m_4.shape));
    out_20.fill = color_2;
    out_20.metrics = float4(0.0, 0.0, 0.0, (m_4.filled ? 1.0 : 0.0));
    if (!(m_4.valid)) {
        BoxVsOut _e25 = out_20;
        const BoxVsOut boxvsout_3 = _e25;
        return boxvsout_3;
    }
    float reach_1 = (m_4.radius + QUAD_MARGIN_PX);
    const float2 _e37 = box_quad_corner(vi_18, float4((m_4.centre - (reach_1).xx), (m_4.centre + (reach_1).xx)), 0.0);
    out_20.local = _e37;
    const float4 _e40 = box_px_to_clip(_e37);
    out_20.pos = _e40;
    BoxVsOut _e41 = out_20;
    const BoxVsOut boxvsout_4 = _e41;
    return boxvsout_4;
}

BoxBody ConstructBoxBody(bool arg0, float4 arg1, float4 arg2, float4 arg3, float4 arg4) {
    BoxBody ret = (BoxBody)0;
    ret.valid = arg0;
    ret.rect = arg1;
    ret.radii = arg2;
    ret.notch = arg3;
    ret.quad = arg4;
    return ret;
}

BoxBody box_fragment_body(BoxVsOut in_21)
{
    const BoxBody boxbody_2 = ConstructBoxBody(true, in_21.rect, in_21.radii, in_21.notch, in_21.rect);
    return boxbody_2;
}

float4 box_body_color(BoxVsOut in_22)
{
    const BoxBody _e1 = box_fragment_body(in_22);
    float2 p_40 = in_22.local;
    const float2 _e5 = box_body_coverage(p_40, _e1, in_22.metrics.x);
    if ((_e5.x <= 0.0)) {
        return (0.0).xxxx;
    }
    float fill_alpha = in_22.fill.w;
    uint _e49 = category_params.horizontal;
    float _e56 = category_params.scale;
    Bar shaded = ConstructBar(in_22.rect, in_22.radii, float4((in_22.fill.xyz / (max(fill_alpha, 1e-6)).xxx), fill_alpha), ConstructMaterial(float4(in_22.material.x, CATEGORY_BAR_ROUGHNESS, in_22.material.y, in_22.material.z), float4(in_22.material.w, in_22.metrics.z, 0.0, 0.0)), float4(((in_22.metrics.x > 0.0) ? 1.0 : 0.0), in_22.metrics.x, float(_e49), 0.0), in_22.outline_color, float4(0.0, _e56, 0.0, 0.0));
    const float3 _e62 = bar_surface(p_40, shaded);
    float4 fill_23 = float4((_e62 * fill_alpha), fill_alpha);
    float4 ring_2 = (in_22.outline_color + (fill_23 * (1.0 - in_22.outline_color.w)));
    return ((fill_23 * (_e5.x - _e5.y)) + (ring_2 * _e5.y));
}

DataPickCandidate box_pick_row(uint row_23)
{
    float best_10 = 1e30;
    uint quad_2 = BOX_QUAD_LOW_STEM;
    uint k_12 = 0u;
    bool local_66 = (bool)0;
    bool local_67 = (bool)0;

    const BoxStats _e1 = box_stats(row_23);
    if (!(_e1.valid)) {
        const DataPickCandidate _e4 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_5 = _e4;
        return datapickcandidate_5;
    }
    const ResolvedBarStyle _e5 = category_geometry_style();
    const ResolvedBarStyle _e6 = box_body_style(_e5, row_23);
    const BoxLayout _e7 = box_layout(_e1, _e6);
    if (!(_e7.valid)) {
        const DataPickCandidate _e10 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_6 = _e10;
        return datapickcandidate_6;
    }
    float4 _e13 = data_pick_query.cursor_ndc_t;
    const float2 _e15 = category_px(_e13.xy);
    const BoxBody _e18 = box_body(_e1, _e7, _e6);
    if (_e18.valid) {
        float _e20 = best_10;
        const float _e21 = box_body_distance(_e15, _e18);
        best_10 = min(_e20, max(_e21, 0.0));
    }
    const ResolvedBarStyle _e25 = box_strokes_style(row_23);
    uint2 loop_bound_18 = uint2(4294967295u, 4294967295u);
    bool loop_init_18 = true;
    while(true) {
        if (all(loop_bound_18 == uint2(0u, 0u))) { break; }
        loop_bound_18 -= uint2(loop_bound_18.y == 0u, 1u);
        if (!loop_init_18) {
            uint _e41 = quad_2;
            quad_2 = (_e41 + 1u);
        }
        loop_init_18 = false;
        uint _e28 = quad_2;
        if ((_e28 <= BOX_QUAD_MEDIAN)) {
        } else {
            break;
        }
        {
            uint _e31 = quad_2;
            if ((_e31 == BOX_QUAD_BODY)) {
                continue;
            }
            uint _e34 = quad_2;
            const BoxStroke _e35 = box_stroke(_e34, _e1, _e7, _e18, _e25);
            if (_e35.enabled) {
                float _e37 = best_10;
                const float4 _e38 = box_stroke_rect(_e35);
                const float _e39 = box_rect_distance(_e15, _e38);
                best_10 = min(_e37, _e39);
            }
        }
    }
    const ResolvedBarStyle _e44 = box_markers_style(row_23);
    const BoxMarker _e45 = box_mean(_e1, _e7, _e44);
    if (_e45.valid) {
        float _e47 = best_10;
        const float _e48 = box_marker_distance(_e15, _e45);
        best_10 = min(_e47, _e48);
    }
    const uint2 _e50 = box_outlier_range(row_23);
    uint outliers = _e50.y;
    uint2 loop_bound_19 = uint2(4294967295u, 4294967295u);
    bool loop_init_19 = true;
    while(true) {
        if (all(loop_bound_19 == uint2(0u, 0u))) { break; }
        loop_bound_19 -= uint2(loop_bound_19.y == 0u, 1u);
        if (!loop_init_19) {
            uint _e62 = k_12;
            k_12 = (_e62 + 1u);
        }
        loop_init_19 = false;
        uint _e54 = k_12;
        if ((_e54 < outliers)) {
        } else {
            break;
        }
        {
            uint _e56 = k_12;
            const BoxMarker _e57 = box_outlier(_e1, _e7, _e44, row_23, _e56);
            if (_e57.valid) {
                float _e59 = best_10;
                const float _e60 = box_marker_distance(_e15, _e57);
                best_10 = min(_e59, _e60);
            }
        }
    }
    float _e65 = best_10;
    const bool _e66 = data_pick_finite(_e65);
    if (!(!(_e66))) {
        float _e74 = data_pick_query.limits.x;
        const bool _e75 = data_pick_finite(_e74);
        local_66 = !(_e75);
    } else {
        local_66 = true;
    }
    bool _e78 = local_66;
    if (!(_e78)) {
        float _e82 = best_10;
        float _e86 = data_pick_query.limits.x;
        local_67 = (_e82 > max(_e86, 0.0));
    } else {
        local_67 = true;
    }
    bool _e91 = local_67;
    if (_e91) {
        const DataPickCandidate _e92 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_7 = _e92;
        return datapickcandidate_7;
    }
    uint _e97 = data_pick_query.data.y;
    float _e101 = best_10;
    const DataPickCandidate datapickcandidate_8 = ConstructDataPickCandidate(1u, _e97, DATA_PICK_KIND_HISTOGRAM_BIN, row_23, 0u, 0u, _e101, row_23);
    return datapickcandidate_8;
}

uint range_lane(uint k_13)
{
    uint _e3 = asuint(category_lanes.Load(k_13*4));
    return _e3;
}

bool range_pair_ge(float2 a_8, float2 b_10)
{
    bool local_68 = (bool)0;
    bool local_69 = (bool)0;

    if (!((a_8.x > b_10.x))) {
        if ((a_8.x == b_10.x)) {
            local_69 = (a_8.y >= b_10.y);
        } else {
            local_69 = false;
        }
        bool _e17 = local_69;
        local_68 = _e17;
    } else {
        local_68 = true;
    }
    bool _e19 = local_68;
    return _e19;
}

RangeBar range_bar(uint row_24, ResolvedBarStyle resolved_7)
{
    RangeBar out_21 = (RangeBar)0;
    bool local_70 = (bool)0;
    bool local_71 = (bool)0;
    bool local_72 = (bool)0;
    float2 ends = (0.0).xx;
    uint k_14 = 0u;
    bool local_73 = (bool)0;
    bool local_74 = (bool)0;

    out_21.valid = false;
    uint _e7 = category_params.count;
    if ((row_24 >= _e7)) {
        RangeBar _e9 = out_21;
        const RangeBar rangebar = _e9;
        return rangebar;
    }
    const BoxValue _e11 = box_value(RANGE_LANE_END, row_24);
    const BoxValue _e13 = box_value(RANGE_LANE_START, row_24);
    uint _e17 = category_params.positions;
    const float2 _e18 = category_pair(_e17, row_24);
    out_21.position = _e18;
    if (!(!(_e11.ok))) {
        local_70 = !(_e13.ok);
    } else {
        local_70 = true;
    }
    bool _e27 = local_70;
    if (!(_e27)) {
        float2 _e32 = out_21.position;
        const bool _e33 = category_finite(_e32);
        local_71 = !(_e33);
    } else {
        local_71 = true;
    }
    bool _e36 = local_71;
    if (_e36) {
        RangeBar _e37 = out_21;
        const RangeBar rangebar_1 = _e37;
        return rangebar_1;
    }
    if ((_e11.pair.x == _e13.pair.x)) {
        local_72 = (_e11.pair.y == _e13.pair.y);
    } else {
        local_72 = false;
    }
    bool _e51 = local_72;
    if (_e51) {
        RangeBar _e52 = out_21;
        const RangeBar rangebar_2 = _e52;
        return rangebar_2;
    }
    out_21.start = _e13.pair;
    out_21.end = _e11.pair;
    float2 _e58 = out_21.position;
    float2 _e60 = out_21.end;
    const BoxLayout _e61 = box_slot(_e58, _e60, resolved_7);
    if (!(_e61.valid)) {
        RangeBar _e64 = out_21;
        const RangeBar rangebar_3 = _e64;
        return rangebar_3;
    }
    uint2 loop_bound_20 = uint2(4294967295u, 4294967295u);
    bool loop_init_20 = true;
    while(true) {
        if (all(loop_bound_20 == uint2(0u, 0u))) { break; }
        loop_bound_20 -= uint2(loop_bound_20.y == 0u, 1u);
        if (!loop_init_20) {
            uint _e86 = k_14;
            k_14 = (_e86 + 1u);
        }
        loop_init_20 = false;
        uint _e70 = k_14;
        if ((_e70 < 2u)) {
        } else {
            break;
        }
        {
            uint _e73 = k_14;
            float2 _e76 = out_21.position;
            float2 _e78 = out_21.start;
            float2 _e80 = out_21.end;
            uint _e81 = k_14;
            const float _e85 = box_along(_e76, ((_e81 == 1u) ? _e80 : _e78));
            ends[min(uint(_e73), 1u)] = _e85;
        }
    }
    float a_25 = ends.x;
    float b_23 = ends.y;
    const bool _e93 = bar_finite(a_25);
    if (!(!(_e93))) {
        const bool _e98 = bar_finite(b_23);
        local_73 = !(_e98);
    } else {
        local_73 = true;
    }
    bool _e101 = local_73;
    if (!(_e101)) {
        local_74 = (a_25 == b_23);
    } else {
        local_74 = true;
    }
    bool _e107 = local_74;
    if (_e107) {
        RangeBar _e108 = out_21;
        const RangeBar rangebar_4 = _e108;
        return rangebar_4;
    }
    out_21.place = _e61;
    out_21.start_px = a_25;
    out_21.end_px = b_23;
    const float4 _e115 = box_rect(_e61.cross0_, _e61.cross1_, a_25, b_23);
    out_21.rect = _e115;
    float r_23 = min(min(max(resolved_7.finish.x, 0.0), (_e61.thickness * 0.5)), (abs((b_23 - a_25)) * 0.5));
    out_21.radii = (r_23).xxxx;
    out_21.valid = true;
    RangeBar _e133 = out_21;
    const RangeBar rangebar_5 = _e133;
    return rangebar_5;
}

CategoryBar range_shape(RangeBar bar_6)
{
    const CategoryBar categorybar_14 = ConstructCategoryBar(bar_6.valid, bar_6.rect, bar_6.radii, 0u, bar_6.end_px, true, (0.0).xxxx, (0.0).xxxx);
    return categorybar_14;
}

BarStyleSlot range_slot(uint k_15)
{
    uint _e3 = bar_style_meta.style_count;
    if ((k_15 < _e3)) {
        BarStyleSlot _e7 = ConstructBarStyleSlot(asfloat(bar_style_slots.Load4(k_15*80+0)), asfloat(bar_style_slots.Load4(k_15*80+16)), asfloat(bar_style_slots.Load4(k_15*80+32)), asfloat(bar_style_slots.Load4(k_15*80+48)), asfloat(bar_style_slots.Load4(k_15*80+64)));
        const BarStyleSlot barstyleslot = _e7;
        return barstyleslot;
    }
    const BarStyleSlot barstyleslot_1 = ConstructBarStyleSlot((0.0).xxxx, (0.0).xxxx, (0.0).xxxx, (0.0).xxxx, (0.0).xxxx);
    return barstyleslot_1;
}

float4 range_slot_fill(uint k_16, float4 fallback)
{
    const BarStyleSlot _e2 = range_slot(k_16);
    return (((naga_f2u32(_e2.params.w) & BAR_STYLE_MASK_FILL) != 0u) ? _e2.fill_color_premul : fallback);
}

float range_stroke_width(uint k_17)
{
    const BarStyleSlot _e1 = range_slot(k_17);
    return (((naga_f2u32(_e1.params.w) & BAR_STYLE_MASK_GAP) != 0u) ? max(_e1.params.y, 0.0) : 0.0);
}

float4 range_fill(uint row_25, RangeBar bar_7, float4 base_10)
{
    bool local_75 = (bool)0;
    bool local_76 = (bool)0;
    bool local_77 = (bool)0;

    const uint _e4 = range_lane(RANGE_LANE_COLOR_MODE);
    if ((_e4 == RANGE_COLOR_ROW)) {
        const uint _e8 = range_lane(RANGE_LANE_STATES);
        if ((_e8 == 0u)) {
            return base_10;
        }
        const float4 _e14 = range_slot_fill((RANGE_SLOT_STATES + naga_mod(row_25, _e8)), base_10);
        return _e14;
    }
    const BoxValue _e16 = box_value(RANGE_LANE_COLOR, row_25);
    if ((_e4 == RANGE_COLOR_DIRECTION)) {
        if (_e16.ok) {
            const float _e23 = box_sum(_e16.pair);
            local_75 = (_e23 == 1.0);
        } else {
            local_75 = false;
        }
        bool _e27 = local_75;
        if (_e27) {
            const float4 _e29 = range_slot_fill(RANGE_SLOT_TOTAL, base_10);
            return _e29;
        }
        const bool _e32 = range_pair_ge(bar_7.end, bar_7.start);
        const float4 _e36 = range_slot_fill((_e32 ? RANGE_SLOT_UP : RANGE_SLOT_DOWN), base_10);
        return _e36;
    }
    if ((_e4 == RANGE_COLOR_STATE)) {
        local_76 = _e16.ok;
    } else {
        local_76 = false;
    }
    bool _e43 = local_76;
    if (_e43) {
        const float _e45 = box_sum(_e16.pair);
        float state = round(_e45);
        if ((state >= 0.0)) {
            const uint _e52 = range_lane(RANGE_LANE_STATES);
            local_77 = (state < float(_e52));
        } else {
            local_77 = false;
        }
        bool _e56 = local_77;
        if (_e56) {
            const float4 _e60 = range_slot_fill((RANGE_SLOT_STATES + naga_f2u32(state)), base_10);
            return _e60;
        }
    }
    return base_10;
}

RangeSplit ConstructRangeSplit(bool arg0, float arg1) {
    RangeSplit ret = (RangeSplit)0;
    ret.ok = arg0;
    ret.along = arg1;
    return ret;
}

RangeSplit range_progress(uint row_26, RangeBar bar_8)
{
    const BoxValue _e3 = box_value(RANGE_LANE_PROGRESS, row_26);
    if (!(_e3.ok)) {
        const RangeSplit rangesplit = ConstructRangeSplit(false, 0.0);
        return rangesplit;
    }
    const float _e10 = box_sum(_e3.pair);
    float share_1 = clamp(_e10, 0.0, 1.0);
    float span_4 = ((bar_8.end.x - bar_8.start.x) + (bar_8.end.y - bar_8.start.y));
    const float _e33 = box_along(bar_8.position, float2(bar_8.start.x, (bar_8.start.y + (span_4 * share_1))));
    const bool _e34 = bar_finite(_e33);
    const RangeSplit rangesplit_1 = ConstructRangeSplit(_e34, _e33);
    return rangesplit_1;
}

RangeRect ConstructRangeRect(bool arg0, float4 arg1) {
    RangeRect ret = (RangeRect)0;
    ret.ok = arg0;
    ret.rect = arg1;
    return ret;
}

RangeRect range_whisker(uint row_27, RangeBar bar_9)
{
    bool local_78 = (bool)0;
    bool local_79 = (bool)0;
    bool local_80 = (bool)0;
    bool local_81 = (bool)0;

    const BoxValue _e3 = box_value(RANGE_LANE_LOW, row_27);
    const BoxValue _e5 = box_value(RANGE_LANE_HIGH, row_27);
    const float _e7 = range_stroke_width(RANGE_SLOT_WHISKER);
    float half_5 = (_e7 * 0.5);
    if (!(!(bar_9.valid))) {
        local_78 = !(_e3.ok);
    } else {
        local_78 = true;
    }
    bool _e18 = local_78;
    if (!(_e18)) {
        local_79 = !(_e5.ok);
    } else {
        local_79 = true;
    }
    bool _e25 = local_79;
    if (!(_e25)) {
        local_80 = !((half_5 > 0.0));
    } else {
        local_80 = true;
    }
    bool _e33 = local_80;
    if (_e33) {
        const RangeRect rangerect = ConstructRangeRect(false, (0.0).xxxx);
        return rangerect;
    }
    const float _e40 = box_along(bar_9.position, _e3.pair);
    const float _e43 = box_along(bar_9.position, _e5.pair);
    const bool _e44 = bar_finite(_e40);
    if (!(!(_e44))) {
        const bool _e49 = bar_finite(_e43);
        local_81 = !(_e49);
    } else {
        local_81 = true;
    }
    bool _e52 = local_81;
    if (_e52) {
        const RangeRect rangerect_1 = ConstructRangeRect(false, (0.0).xxxx);
        return rangerect_1;
    }
    const float4 _e64 = box_rect((bar_9.place.middle - half_5), (bar_9.place.middle + half_5), _e40, _e43);
    const RangeRect rangerect_2 = ConstructRangeRect(true, _e64);
    return rangerect_2;
}

RangeRect range_connector(uint row_28, RangeBar bar_10, ResolvedBarStyle resolved_8)
{
    bool local_82 = (bool)0;

    const float _e4 = range_stroke_width(RANGE_SLOT_CONNECTOR);
    float half_6 = (_e4 * 0.5);
    if (!(!(bar_10.valid))) {
        local_82 = !((half_6 > 0.0));
    } else {
        local_82 = true;
    }
    bool _e16 = local_82;
    if (_e16) {
        const RangeRect rangerect_3 = ConstructRangeRect(false, (0.0).xxxx);
        return rangerect_3;
    }
    const RangeBar _e23 = range_bar((row_28 + 1u), resolved_8);
    if (!(_e23.valid)) {
        const RangeRect rangerect_4 = ConstructRangeRect(false, (0.0).xxxx);
        return rangerect_4;
    }
    bool ahead = (_e23.place.middle > bar_10.place.middle);
    float c0_1 = (ahead ? bar_10.place.cross1_ : _e23.place.cross1_);
    float c1_1 = (ahead ? _e23.place.cross0_ : bar_10.place.cross0_);
    if (!((c1_1 > c0_1))) {
        const RangeRect rangerect_5 = ConstructRangeRect(false, (0.0).xxxx);
        return rangerect_5;
    }
    const float4 _e56 = box_rect(c0_1, c1_1, (bar_10.end_px - half_6), (bar_10.end_px + half_6));
    const RangeRect rangerect_6 = ConstructRangeRect(true, _e56);
    return rangerect_6;
}

RangeVsOut range_vs_empty()
{
    RangeVsOut out_22 = (RangeVsOut)0;

    out_22.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_22.local = (0.0).xx;
    out_22.rect = (0.0).xxxx;
    out_22.radii = (0.0).xxxx;
    out_22.fill = (0.0).xxxx;
    out_22.outline_color = (0.0).xxxx;
    out_22.material = (0.0).xxxx;
    out_22.metrics = (0.0).xxxx;
    out_22.progress = (0.0).xxxx;
    out_22.draws = RANGE_DRAW_FLAT;
    RangeVsOut _e33 = out_22;
    const RangeVsOut rangevsout = _e33;
    return rangevsout;
}

RangeVsOut range_flat_vertex(uint vi_19, RangeRect rect_3, float4 color_3)
{
    RangeVsOut out_23 = (RangeVsOut)0;

    const RangeVsOut _e3 = range_vs_empty();
    out_23 = _e3;
    out_23.fill = color_3;
    if (!(rect_3.ok)) {
        RangeVsOut _e8 = out_23;
        const RangeVsOut rangevsout_1 = _e8;
        return rangevsout_1;
    }
    const float2 _e11 = box_quad_corner(vi_19, rect_3.rect, 0.0);
    out_23.local = _e11;
    const float4 _e14 = box_px_to_clip(_e11);
    out_23.pos = _e14;
    RangeVsOut _e15 = out_23;
    const RangeVsOut rangevsout_2 = _e15;
    return rangevsout_2;
}

RangeVsOut range_body_vertex(uint vi_20, uint row_29, RangeBar bar_11, ResolvedBarStyle resolved_9)
{
    RangeVsOut out_24 = (RangeVsOut)0;
    bool local_83 = (bool)0;

    const RangeVsOut _e4 = range_vs_empty();
    out_24 = _e4;
    out_24.draws = RANGE_DRAW_BODY;
    out_24.rect = bar_11.rect;
    out_24.radii = bar_11.radii;
    const float4 _e14 = range_fill(row_29, bar_11, resolved_9.fill_color_premul);
    out_24.fill = _e14;
    out_24.outline_color = resolved_9.border_color_premul;
    out_24.material = resolved_9.material;
    uint _e21 = category_params.seed;
    uint seed_4 = naga_mod((_e21 ^ (row_29 * 2654435761u)), 4096u);
    out_24.metrics = float4(resolved_9.border_width_px, resolved_9.finish.y, float(seed_4), 0.0);
    const RangeSplit _e34 = range_progress(row_29, bar_11);
    const BarStyleSlot _e36 = range_slot(RANGE_SLOT_PROGRESS);
    bool has_opacity = ((naga_f2u32(_e36.params.w) & BAR_STYLE_MASK_WIDTH_RATIO) != 0u);
    if (_e34.ok) {
        local_83 = has_opacity;
    } else {
        local_83 = false;
    }
    bool _e48 = local_83;
    if (_e48) {
        out_24.progress = float4(_e34.along, ((bar_11.end_px > bar_11.start_px) ? 1.0 : -1.0), clamp(_e36.params.z, 0.0, 1.0), 0.0);
    }
    if (!(bar_11.valid)) {
        RangeVsOut _e66 = out_24;
        const RangeVsOut rangevsout_3 = _e66;
        return rangevsout_3;
    }
    const float2 _e69 = box_quad_corner(vi_20, bar_11.rect, 1.0);
    out_24.local = _e69;
    const float4 _e72 = box_px_to_clip(_e69);
    out_24.pos = _e72;
    RangeVsOut _e73 = out_24;
    const RangeVsOut rangevsout_4 = _e73;
    return rangevsout_4;
}

float4 range_body_color(RangeVsOut in_23)
{
    float4 color_4 = (float4)0;

    CategoryBar bar_17 = ConstructCategoryBar(true, in_23.rect, in_23.radii, 0u, 0.0, true, (0.0).xxxx, (0.0).xxxx);
    float2 p_41 = in_23.local;
    const float2 _e15 = category_coverage(p_41, bar_17, in_23.metrics.x);
    if ((_e15.x <= 0.0)) {
        return (0.0).xxxx;
    }
    float fill_alpha_1 = max(in_23.fill.w, 1e-6);
    uint _e61 = category_params.horizontal;
    float _e68 = category_params.scale;
    Bar shaded_1 = ConstructBar(in_23.rect, in_23.radii, float4((in_23.fill.xyz / (fill_alpha_1).xxx), in_23.fill.w), ConstructMaterial(float4(in_23.material.x, CATEGORY_BAR_ROUGHNESS, in_23.material.y, in_23.material.z), float4(in_23.material.w, in_23.metrics.z, 0.0, 0.0)), float4(((in_23.metrics.x > 0.0) ? 1.0 : 0.0), in_23.metrics.x, float(_e61), 0.0), in_23.outline_color, float4(0.0, _e68, 0.0, 0.0));
    float outline_alpha = in_23.outline_color.w;
    float3 outline_rgb = (in_23.outline_color.xyz / (max(outline_alpha, 1e-6)).xxx);
    const float3 _e82 = bar_surface(p_41, shaded_1);
    float3 c_4 = lerp(_e82, outline_rgb, ((outline_alpha * _e15.y) / max(_e15.x, 0.001)));
    color_4 = float4((c_4 * _e15.x), _e15.x);
    if ((in_23.progress.y != 0.0)) {
        uint _e103 = category_params.horizontal;
        float along_6 = ((_e103 != 0u) ? p_41.x : p_41.y);
        float past = clamp((((along_6 - in_23.progress.x) * in_23.progress.y) + 0.5), 0.0, 1.0);
        float4 _e118 = color_4;
        color_4 = (_e118 * lerp(1.0, in_23.progress.z, past));
    }
    float4 _e124 = color_4;
    return _e124;
}

DataPickCandidate range_pick_row(uint row_30)
{
    float best_11 = (float)0;
    bool local_84 = (bool)0;
    bool local_85 = (bool)0;

    const ResolvedBarStyle _e1 = category_geometry_style();
    const ResolvedBarStyle _e2 = resolve_bar_style(_e1, row_30);
    const RangeBar _e3 = range_bar(row_30, _e2);
    if (!(_e3.valid)) {
        const DataPickCandidate _e6 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_9 = _e6;
        return datapickcandidate_9;
    }
    float4 _e9 = data_pick_query.cursor_ndc_t;
    const float2 _e11 = category_px(_e9.xy);
    const CategoryBar _e12 = range_shape(_e3);
    const float _e13 = category_bar_distance(_e11, _e12);
    best_11 = max(_e13, 0.0);
    const RangeRect _e17 = range_whisker(row_30, _e3);
    if (_e17.ok) {
        float _e19 = best_11;
        const float _e21 = box_rect_distance(_e11, _e17.rect);
        best_11 = min(_e19, _e21);
    }
    const RangeRect _e23 = range_connector(row_30, _e3, _e2);
    if (_e23.ok) {
        float _e25 = best_11;
        const float _e27 = box_rect_distance(_e11, _e23.rect);
        best_11 = min(_e25, _e27);
    }
    float _e29 = best_11;
    const bool _e30 = data_pick_finite(_e29);
    if (!(!(_e30))) {
        float _e38 = data_pick_query.limits.x;
        const bool _e39 = data_pick_finite(_e38);
        local_84 = !(_e39);
    } else {
        local_84 = true;
    }
    bool _e42 = local_84;
    if (!(_e42)) {
        float _e46 = best_11;
        float _e50 = data_pick_query.limits.x;
        local_85 = (_e46 > max(_e50, 0.0));
    } else {
        local_85 = true;
    }
    bool _e55 = local_85;
    if (_e55) {
        const DataPickCandidate _e56 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_10 = _e56;
        return datapickcandidate_10;
    }
    uint _e61 = data_pick_query.data.y;
    float _e69 = best_11;
    const DataPickCandidate datapickcandidate_11 = ConstructDataPickCandidate(1u, _e61, DATA_PICK_KIND_HISTOGRAM_BIN, row_30, asuint(abs((_e3.end_px - _e3.start_px))), 0u, _e69, row_30);
    return datapickcandidate_11;
}

float range_link_width_px()
{
    const uint _e1 = range_lane(RANGE_LANE_LINK_WIDTH);
    return max(asfloat(_e1), 0.0);
}

float range_link_head_px()
{
    const uint _e1 = range_lane(RANGE_LANE_LINK_HEAD);
    return max(asfloat(_e1), 0.0);
}

float range_link_inset_px()
{
    const uint _e1 = range_lane(RANGE_LANE_LINK_INSET);
    return max(asfloat(_e1), 0.0);
}

uint range_link_count()
{
    const uint _e1 = range_lane(RANGE_LANE_LINK_COUNT);
    return _e1;
}

uint2 range_link_row(uint i_11, uint k_18)
{
    const uint _e7 = range_lane(((RANGE_LINK_LANES + (i_11 * RANGE_LINK_STRIDE)) + k_18));
    uint _e10 = category_params.count;
    if ((_e7 >= _e10)) {
        return uint2(0u, 0u);
    }
    return uint2(_e7, 1u);
}

float range_link_stored_exit(uint i_12)
{
    const uint _e7 = range_lane(((RANGE_LINK_LANES + (i_12 * RANGE_LINK_STRIDE)) + 2u));
    float o_1 = asfloat(_e7);
    if ((o_1 >= 0.0)) {
        return o_1;
    }
    return -1.0;
}

float2 range_link_px(float along_1, float across)
{
    uint _e4 = category_params.horizontal;
    if ((_e4 != 0u)) {
        return float2(along_1, across);
    }
    return float2(across, along_1);
}

float2 range_link_band(RangeBar bar_12)
{
    uint _e3 = category_params.horizontal;
    if ((_e3 != 0u)) {
        return float2(min(bar_12.rect.y, bar_12.rect.w), max(bar_12.rect.y, bar_12.rect.w));
    }
    return float2(min(bar_12.rect.x, bar_12.rect.z), max(bar_12.rect.x, bar_12.rect.z));
}

float range_link_scale()
{
    float _e2 = category_params.scale;
    return max(_e2, 0.001);
}

RangeLinkRoute range_link_route(uint i_13)
{
    RangeLinkRoute out_25 = (RangeLinkRoute)0;
    bool local_86 = (bool)0;
    bool local_87 = (bool)0;
    float along_2 = (float)0;
    float exit_u = (float)0;
    float down = 1.0;
    float exit_c = (float)0;

    out_25.valid = false;
    const uint _e4 = range_link_count();
    if ((i_13 >= _e4)) {
        RangeLinkRoute _e6 = out_25;
        const RangeLinkRoute rangelinkroute = _e6;
        return rangelinkroute;
    }
    const uint2 _e8 = range_link_row(i_13, 0u);
    const uint2 _e10 = range_link_row(i_13, 1u);
    if (!((_e8.y == 0u))) {
        local_86 = (_e10.y == 0u);
    } else {
        local_86 = true;
    }
    bool _e21 = local_86;
    if (_e21) {
        RangeLinkRoute _e22 = out_25;
        const RangeLinkRoute rangelinkroute_1 = _e22;
        return rangelinkroute_1;
    }
    const ResolvedBarStyle _e23 = category_geometry_style();
    const RangeBar _e25 = range_bar(_e8.x, _e23);
    const RangeBar _e27 = range_bar(_e10.x, _e23);
    if (!(!(_e25.valid))) {
        local_87 = !(_e27.valid);
    } else {
        local_87 = true;
    }
    bool _e36 = local_87;
    if (_e36) {
        RangeLinkRoute _e37 = out_25;
        const RangeLinkRoute rangelinkroute_2 = _e37;
        return rangelinkroute_2;
    }
    float s_17 = ((_e27.end_px >= _e27.start_px) ? 1.0 : -1.0);
    const float2 _e44 = range_link_band(_e25);
    const float2 _e45 = range_link_band(_e27);
    float a_mid = (0.5 * (_e44.x + _e44.y));
    float b_mid = (0.5 * (_e45.x + _e45.y));
    const float _e56 = range_link_head_px();
    const float _e57 = range_link_scale();
    float gap_5 = (RANGE_LINK_TIP_GAP_PX * _e57);
    float lead = (RANGE_LINK_LEAD_PX * _e57);
    float tip_u = ((_e27.start_px * s_17) - gap_5);
    float a_first = min((_e25.start_px * s_17), (_e25.end_px * s_17));
    float a_last = max((_e25.start_px * s_17), (_e25.end_px * s_17));
    const float _e75 = range_link_stored_exit(i_13);
    const float _e76 = range_link_inset_px();
    along_2 = min((a_first + _e76), a_last);
    if ((_e75 >= 0.0)) {
        along_2 = (a_first + (clamp(_e75, 0.0, 1.0) * (a_last - a_first)));
    }
    float _e88 = along_2;
    exit_u = min(_e88, ((tip_u - _e56) - lead));
    exit_c = _e44.y;
    if ((b_mid < a_mid)) {
        down = -1.0;
        exit_c = _e44.x;
    }
    if ((abs((b_mid - a_mid)) < (RANGE_LINK_SAME_ROW_PX * _e57))) {
        exit_c = b_mid;
        exit_u = min(a_last, ((tip_u - _e56) - lead));
    }
    float _e109 = exit_u;
    float _e111 = exit_c;
    const float2 _e112 = range_link_px((_e109 * s_17), _e111);
    out_25.exit = _e112;
    float _e114 = exit_u;
    const float2 _e116 = range_link_px((_e114 * s_17), b_mid);
    out_25.corner = _e116;
    const float2 _e119 = range_link_px((tip_u * s_17), b_mid);
    out_25.tip = _e119;
    const float2 _e122 = range_link_px(s_17, 0.0);
    out_25.dir = _e122;
    float _e125 = down;
    const float2 _e126 = range_link_px(0.0, _e125);
    out_25.down = _e126;
    float _e127 = exit_c;
    float first_1 = abs((b_mid - _e127));
    float _e130 = exit_u;
    float last = (tip_u - _e130);
    out_25.radius = max(min((RANGE_LINK_CORNER_PX * _e57), min(first_1, last)), 0.0);
    out_25.span = (a_last - a_first);
    out_25.valid = true;
    RangeLinkRoute _e143 = out_25;
    const RangeLinkRoute rangelinkroute_3 = _e143;
    return rangelinkroute_3;
}

float range_link_segment_distance(float2 p_31, float2 a_9, float2 b_11)
{
    float2 ab = (b_11 - a_9);
    float t_10 = clamp((dot((p_31 - a_9), ab) / max(dot(ab, ab), 1e-6)), 0.0, 1.0);
    return length((p_31 - (a_9 + (ab * t_10))));
}

typedef float2 ret_Constructarray2_float2_[2];
ret_Constructarray2_float2_ Constructarray2_float2_(float2 arg0, float2 arg1) {
    float2 ret[2] = { arg0, arg1 };
    return ret;
}

typedef float2 ret_range_link_arms[2];
ret_range_link_arms range_link_arms(RangeLinkRoute r_11)
{
    const float _e1 = range_link_head_px();
    float2 n_8 = float2(-(r_11.dir.y), r_11.dir.x);
    float2 base_15 = (r_11.tip - (r_11.dir * _e1));
    float2 spread_1 = (n_8 * (_e1 * RANGE_LINK_CHEVRON_SPREAD));
    return Constructarray2_float2_((base_15 + spread_1), (base_15 - spread_1));
}

float range_link_distance(RangeLinkRoute r_12, float2 p_32)
{
    float d_3 = (float)0;
    bool local_88 = (bool)0;

    float2 start_3 = (r_12.corner - (r_12.down * r_12.radius));
    float2 end_4 = (r_12.corner + (r_12.dir * r_12.radius));
    const float _e13 = range_link_segment_distance(p_32, r_12.exit, start_3);
    const float _e15 = range_link_segment_distance(p_32, end_4, r_12.tip);
    d_3 = min(_e13, _e15);
    if ((r_12.radius > 0.0)) {
        float2 centre_12 = (start_3 + (r_12.dir * r_12.radius));
        float2 q_9 = (p_32 - centre_12);
        if ((dot(q_9, -(r_12.dir)) >= 0.0)) {
            local_88 = (dot(q_9, r_12.down) >= 0.0);
        } else {
            local_88 = false;
        }
        bool _e38 = local_88;
        if (_e38) {
            float _e39 = d_3;
            d_3 = min(_e39, abs((length(q_9) - r_12.radius)));
        } else {
            float _e45 = d_3;
            d_3 = min(_e45, min(length((p_32 - start_3)), length((p_32 - end_4))));
        }
    }
    const float _e52 = range_link_head_px();
    if ((_e52 > 0.0)) {
        const float2 _e55[2] = range_link_arms(r_12);
        float _e56 = d_3;
        const float _e59 = range_link_segment_distance(p_32, r_12.tip, _e55[0]);
        d_3 = min(_e56, _e59);
        float _e61 = d_3;
        const float _e64 = range_link_segment_distance(p_32, r_12.tip, _e55[1]);
        d_3 = min(_e61, _e64);
    }
    float _e66 = d_3;
    return _e66;
}

RangeLinkVsOut range_link_empty()
{
    RangeLinkVsOut out_26 = (RangeLinkVsOut)0;

    out_26.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_26.local = (0.0).xx;
    out_26.link = (0.0).xx;
    out_26.color = (0.0).xxxx;
    RangeLinkVsOut _e16 = out_26;
    const RangeLinkVsOut rangelinkvsout = _e16;
    return rangelinkvsout;
}

typedef float2 ret_Constructarray6_float2_[6];
ret_Constructarray6_float2_ Constructarray6_float2_(float2 arg0, float2 arg1, float2 arg2, float2 arg3, float2 arg4, float2 arg5) {
    float2 ret[6] = { arg0, arg1, arg2, arg3, arg4, arg5 };
    return ret;
}

float2 range_link_corner(uint vi_21, float2 lo_1, float2 hi_1)
{
    float2 corners_2[6] = Constructarray6_float2_(float2(0.0, 0.0), float2(1.0, 0.0), float2(0.0, 1.0), float2(0.0, 1.0), float2(1.0, 0.0), float2(1.0, 1.0));
    return lerp(lo_1, hi_1, corners_2[min(uint(naga_mod(vi_21, 6u)), 5u)]);
}

RangeLinkVsOut range_link_vertex(uint vi_22, uint i_14, float half_1, float4 color_5)
{
    RangeLinkVsOut out_27 = (RangeLinkVsOut)0;

    const RangeLinkRoute _e4 = range_link_route(i_14);
    if (!(_e4.valid)) {
        const RangeLinkVsOut _e7 = range_link_empty();
        const RangeLinkVsOut rangelinkvsout_1 = _e7;
        return rangelinkvsout_1;
    }
    const RangeLinkVsOut _e8 = range_link_empty();
    out_27 = _e8;
    out_27.color = color_5;
    out_27.link = float2(float(i_14), half_1);
    const float2 _e14[2] = range_link_arms(_e4);
    float2 pad = ((half_1 + 1.0)).xx;
    float2 lo_8 = (min(min(min(_e4.exit, _e4.tip), min(_e14[0], _e14[1])), _e4.corner) - pad);
    float2 hi_8 = (max(max(max(_e4.exit, _e4.tip), max(_e14[0], _e14[1])), _e4.corner) + pad);
    const float2 _e38 = range_link_corner(vi_22, lo_8, hi_8);
    out_27.local = _e38;
    const float4 _e41 = box_px_to_clip(_e38);
    out_27.pos = _e41;
    RangeLinkVsOut _e42 = out_27;
    const RangeLinkVsOut rangelinkvsout_2 = _e42;
    return rangelinkvsout_2;
}

float range_link_coverage(RangeLinkVsOut in_24)
{
    const RangeLinkRoute _e6 = range_link_route(naga_f2u32((in_24.link.x + 0.5)));
    if (!(_e6.valid)) {
        return 0.0;
    }
    const float _e11 = range_link_distance(_e6, in_24.local);
    return clamp(((in_24.link.y - _e11) + 0.5), 0.0, 1.0);
}

DataPickCandidate range_link_pick(uint i_15)
{
    float best_12 = (float)0;
    bool local_89 = (bool)0;
    bool local_90 = (bool)0;

    const RangeLinkRoute _e1 = range_link_route(i_15);
    if (!(_e1.valid)) {
        const DataPickCandidate _e4 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_12 = _e4;
        return datapickcandidate_12;
    }
    float4 _e7 = data_pick_query.cursor_ndc_t;
    const float2 _e9 = category_px(_e7.xy);
    const float _e10 = range_link_distance(_e1, _e9);
    best_12 = _e10;
    float _e12 = best_12;
    const float _e13 = range_link_width_px();
    best_12 = max((_e12 - (_e13 * 0.5)), 0.0);
    float _e19 = best_12;
    const bool _e20 = data_pick_finite(_e19);
    if (!(!(_e20))) {
        float _e28 = data_pick_query.limits.x;
        const bool _e29 = data_pick_finite(_e28);
        local_89 = !(_e29);
    } else {
        local_89 = true;
    }
    bool _e32 = local_89;
    if (!(_e32)) {
        float _e36 = best_12;
        float _e40 = data_pick_query.limits.x;
        local_90 = (_e36 > max(_e40, 0.0));
    } else {
        local_90 = true;
    }
    bool _e45 = local_90;
    if (_e45) {
        const DataPickCandidate _e46 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_13 = _e46;
        return datapickcandidate_13;
    }
    uint _e51 = data_pick_query.data.y;
    float _e58 = best_12;
    const DataPickCandidate datapickcandidate_14 = ConstructDataPickCandidate(1u, _e51, DATA_PICK_KIND_HISTOGRAM_BIN, i_15, asuint(max(_e1.span, 0.0)), 0u, _e58, i_15);
    return datapickcandidate_14;
}

uint violin_lane(uint h_1, uint k_19)
{
    uint _e9 = asuint(category_lanes.Load(((VIOLIN_HALF_BASE + (h_1 * VIOLIN_HALF_LANES)) + k_19)*4));
    return _e9;
}

uint violin_group(uint h_2, uint s_12)
{
    bool local_91 = (bool)0;
    uint lo_2 = 0u;
    uint hi_2 = (uint)0;

    const uint _e3 = violin_lane(h_2, VIOLIN_HALF_OFFSETS);
    const uint _e5 = violin_lane(h_2, VIOLIN_HALF_GROUPS);
    if (!((_e5 == 0u))) {
        const uint _e12 = box_ragged_offset(_e3, 0u);
        local_91 = (_e12 > s_12);
    } else {
        local_91 = true;
    }
    bool _e15 = local_91;
    if (_e15) {
        return _e5;
    }
    hi_2 = _e5;
    uint2 loop_bound_21 = uint2(4294967295u, 4294967295u);
    while(true) {
        if (all(loop_bound_21 == uint2(0u, 0u))) { break; }
        loop_bound_21 -= uint2(loop_bound_21.y == 0u, 1u);
        uint _e19 = hi_2;
        uint _e20 = lo_2;
        if (((_e19 - _e20) <= 1u)) {
            break;
        }
        uint _e24 = lo_2;
        uint _e25 = hi_2;
        uint _e26 = lo_2;
        uint mid_1 = (_e24 + naga_div((_e25 - _e26), 2u));
        const uint _e31 = box_ragged_offset(_e3, mid_1);
        if ((_e31 <= s_12)) {
            lo_2 = mid_1;
        } else {
            hi_2 = mid_1;
        }
    }
    uint _e33 = lo_2;
    const uint _e36 = box_ragged_offset(_e3, (_e33 + 1u));
    if ((_e36 <= s_12)) {
        return _e5;
    }
    uint _e38 = lo_2;
    return _e38;
}

ViolinPoint ConstructViolinPoint(bool arg0, float arg1, float arg2) {
    ViolinPoint ret = (ViolinPoint)0;
    ret.ok = arg0;
    ret.along = arg1;
    ret.width = arg2;
    return ret;
}

ViolinPoint violin_point(uint h_3, uint s_13, float2 position_4, float thickness_1)
{
    bool local_92 = (bool)0;
    bool local_93 = (bool)0;
    bool local_94 = (bool)0;

    const uint _e5 = violin_lane(h_3, VIOLIN_HALF_VALUES);
    const float2 _e6 = category_pair(_e5, s_13);
    const uint _e8 = violin_lane(h_3, VIOLIN_HALF_DENSITY);
    const float2 _e9 = category_pair(_e8, s_13);
    const uint _e11 = violin_lane(h_3, VIOLIN_HALF_SCALE);
    float scale_1 = asfloat(_e11);
    const bool _e13 = category_finite(_e6);
    if (!(!(_e13))) {
        const bool _e18 = category_finite(_e9);
        local_92 = !(_e18);
    } else {
        local_92 = true;
    }
    bool _e21 = local_92;
    if (!(_e21)) {
        local_93 = !((scale_1 > 0.0));
    } else {
        local_93 = true;
    }
    bool _e29 = local_93;
    if (_e29) {
        const ViolinPoint violinpoint = ConstructViolinPoint(false, 0.0, 0.0);
        return violinpoint;
    }
    const float _e34 = box_along(position_4, _e6);
    const float _e35 = box_sum(_e9);
    float width_2 = ((max((_e35 / scale_1), 0.0) * thickness_1) * 0.5);
    const bool _e42 = bar_finite(_e34);
    if (_e42) {
        const bool _e45 = bar_finite(width_2);
        local_94 = _e45;
    } else {
        local_94 = false;
    }
    bool _e47 = local_94;
    const ViolinPoint violinpoint_1 = ConstructViolinPoint(_e47, _e34, width_2);
    return violinpoint_1;
}

uint2 violin_instance(uint inst_4)
{
    uint first_2 = asuint(category_lanes.Load(4));
    if ((inst_4 < first_2)) {
        return uint2(0u, inst_4);
    }
    return uint2(1u, (inst_4 - first_2));
}

float violin_side_sign(uint h_4)
{
    const uint _e2 = violin_lane(h_4, VIOLIN_HALF_SIDE);
    if ((_e2 == VIOLIN_SIDE_BOTH)) {
        return 0.0;
    }
    uint _e8 = category_params.horizontal;
    float low_1 = ((_e8 != 0u) ? 1.0 : -1.0);
    return ((_e2 == VIOLIN_SIDE_LOW) ? low_1 : -(low_1));
}

ViolinSegment violin_segment(uint h_5, uint s_14, ResolvedBarStyle resolved_10)
{
    ViolinSegment out_28 = (ViolinSegment)0;
    bool local_95 = (bool)0;
    bool local_96 = (bool)0;

    out_28.valid = false;
    const uint _e6 = violin_group(h_5, s_14);
    const uint _e8 = violin_lane(h_5, VIOLIN_HALF_GROUPS);
    if (!((_e6 >= _e8))) {
        uint _e15 = category_params.count;
        local_95 = (_e6 >= _e15);
    } else {
        local_95 = true;
    }
    bool _e18 = local_95;
    if (_e18) {
        ViolinSegment _e19 = out_28;
        const ViolinSegment violinsegment = _e19;
        return violinsegment;
    }
    const uint _e21 = violin_lane(h_5, VIOLIN_HALF_OFFSETS);
    const uint _e22 = box_ragged_offset(_e21, _e6);
    const uint _e25 = box_ragged_offset(_e21, (_e6 + 1u));
    if (((s_14 + 1u) >= _e25)) {
        ViolinSegment _e29 = out_28;
        const ViolinSegment violinsegment_1 = _e29;
        return violinsegment_1;
    }
    uint _e32 = category_params.positions;
    const float2 _e33 = category_pair(_e32, _e6);
    const bool _e34 = category_finite(_e33);
    if (!(_e34)) {
        ViolinSegment _e36 = out_28;
        const ViolinSegment violinsegment_2 = _e36;
        return violinsegment_2;
    }
    const uint _e38 = violin_lane(h_5, VIOLIN_HALF_VALUES);
    const float2 _e39 = category_pair(_e38, s_14);
    const BoxLayout _e40 = box_slot(_e33, _e39, resolved_10);
    if (!(_e40.valid)) {
        ViolinSegment _e43 = out_28;
        const ViolinSegment violinsegment_3 = _e43;
        return violinsegment_3;
    }
    out_28.group = _e6;
    out_28.place = _e40;
    const ViolinPoint _e48 = violin_point(h_5, s_14, _e33, _e40.thickness);
    out_28.a = _e48;
    const ViolinPoint _e53 = violin_point(h_5, (s_14 + 1u), _e33, _e40.thickness);
    out_28.b = _e53;
    out_28.prev = ConstructViolinPoint(false, 0.0, 0.0);
    out_28.next = ConstructViolinPoint(false, 0.0, 0.0);
    if ((s_14 > _e22)) {
        const ViolinPoint _e69 = violin_point(h_5, (s_14 - 1u), _e33, _e40.thickness);
        out_28.prev = _e69;
    }
    if (((s_14 + 2u) < _e25)) {
        const ViolinPoint _e77 = violin_point(h_5, (s_14 + 2u), _e33, _e40.thickness);
        out_28.next = _e77;
    }
    bool _e81 = out_28.a.ok;
    if (_e81) {
        bool _e86 = out_28.b.ok;
        local_96 = _e86;
    } else {
        local_96 = false;
    }
    bool _e88 = local_96;
    out_28.valid = _e88;
    ViolinSegment _e89 = out_28;
    const ViolinSegment violinsegment_4 = _e89;
    return violinsegment_4;
}

ResolvedBarStyle violin_style_over(ResolvedBarStyle base_in, uint h_6, uint row_31)
{
    ResolvedBarStyle base_11 = (ResolvedBarStyle)0;

    base_11 = base_in;
    uint _e6 = bar_style_meta.style_count;
    if ((h_6 < _e6)) {
        ResolvedBarStyle _e8 = base_11;
        BarStyleSlot _e11 = ConstructBarStyleSlot(asfloat(bar_style_slots.Load4(h_6*80+0)), asfloat(bar_style_slots.Load4(h_6*80+16)), asfloat(bar_style_slots.Load4(h_6*80+32)), asfloat(bar_style_slots.Load4(h_6*80+48)), asfloat(bar_style_slots.Load4(h_6*80+64)));
        const ResolvedBarStyle _e12 = apply_bar_style_slot(_e8, _e11);
        base_11 = _e12;
    }
    ResolvedBarStyle _e13 = base_11;
    const ResolvedBarStyle _e14 = resolve_bar_style(_e13, row_31);
    const ResolvedBarStyle resolvedbarstyle_9 = _e14;
    return resolvedbarstyle_9;
}

ResolvedBarStyle violin_style(uint h_7, uint row_32)
{
    const ResolvedBarStyle _e2 = category_base_style();
    const ResolvedBarStyle _e3 = violin_style_over(_e2, h_7, row_32);
    const ResolvedBarStyle resolvedbarstyle_10 = _e3;
    return resolvedbarstyle_10;
}

ViolinVsOut violin_vs_empty()
{
    ViolinVsOut out_29 = (ViolinVsOut)0;

    out_29.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_29.local = (0.0).xx;
    out_29.segment = (0.0).xxxx;
    out_29.neighbours = (0.0).xxxx;
    out_29.frame = (0.0).xxxx;
    out_29.fill = (0.0).xxxx;
    out_29.outline_color = (0.0).xxxx;
    out_29.metrics = (0.0).xxxx;
    ViolinVsOut _e28 = out_29;
    const ViolinVsOut violinvsout = _e28;
    return violinvsout;
}

ViolinVsOut violin_vertex(uint vi_23, uint h_8, ViolinSegment seg, ResolvedBarStyle resolved_11, float outline_2)
{
    ViolinVsOut out_30 = (ViolinVsOut)0;
    float reach = (float)0;
    float c0_ = (float)0;
    float c1_ = (float)0;

    const ViolinVsOut _e5 = violin_vs_empty();
    out_30 = _e5;
    out_30.fill = resolved_11.fill_color_premul;
    out_30.outline_color = resolved_11.border_color_premul;
    out_30.metrics = float4(outline_2, resolved_11.finish.y, 0.0, 0.0);
    const float _e17 = violin_side_sign(h_8);
    out_30.segment = float4(seg.a.along, seg.a.width, seg.b.along, seg.b.width);
    out_30.neighbours = float4(seg.prev.along, seg.prev.width, seg.next.along, seg.next.width);
    out_30.frame = float4(seg.place.middle, _e17, (seg.prev.ok ? 1.0 : 0.0), (seg.next.ok ? 1.0 : 0.0));
    reach = max(seg.a.width, seg.b.width);
    if (seg.prev.ok) {
        float _e60 = reach;
        reach = max(_e60, seg.prev.width);
    }
    if (seg.next.ok) {
        float _e66 = reach;
        reach = max(_e66, seg.next.width);
    }
    float margin_1 = ((outline_2 * 0.5) + 1.0);
    float _e74 = reach;
    reach = (_e74 + margin_1);
    float _e78 = reach;
    c0_ = (seg.place.middle - _e78);
    float _e83 = reach;
    c1_ = (seg.place.middle + _e83);
    if ((_e17 > 0.0)) {
        c0_ = (seg.place.middle - margin_1);
    } else {
        if ((_e17 < 0.0)) {
            c1_ = (seg.place.middle + margin_1);
        }
    }
    float a0_ = (min(seg.a.along, seg.b.along) - margin_1);
    float a1_ = (max(seg.a.along, seg.b.along) + margin_1);
    float _e108 = c0_;
    float _e109 = c1_;
    const float4 _e110 = box_rect(_e108, _e109, a0_, a1_);
    const float2 _e112 = box_quad_corner(vi_23, _e110, 0.0);
    out_30.local = _e112;
    const float4 _e115 = box_px_to_clip(_e112);
    out_30.pos = _e115;
    ViolinVsOut _e116 = out_30;
    const ViolinVsOut violinvsout_1 = _e116;
    return violinvsout_1;
}

float violin_edge_distance(float2 q, float2 a_10, float2 b_12)
{
    bool local_97 = (bool)0;
    float t_4 = 0.0;

    if (!((a_10.y > 0.0))) {
        local_97 = !((b_12.y > 0.0));
    } else {
        local_97 = false;
    }
    bool _e14 = local_97;
    if (_e14) {
        return 1e30;
    }
    float2 ab_1 = (b_12 - a_10);
    float len2_ = dot(ab_1, ab_1);
    if ((len2_ > 0.0)) {
        t_4 = clamp((dot((q - a_10), ab_1) / len2_), 0.0, 1.0);
    }
    float _e28 = t_4;
    return length((q - (a_10 + (ab_1 * _e28))));
}

float2 violin_coverage(float2 p_33, ViolinVsOut in_25, float width)
{
    bool local_98 = (bool)0;
    bool local_99 = (bool)0;
    bool local_100 = (bool)0;
    bool local_101 = (bool)0;
    bool local_102 = (bool)0;
    bool local_103 = (bool)0;
    bool local_104 = (bool)0;
    float u = (float)0;
    float fill = 0.0;
    float t_5 = 0.0;
    float d_4 = (float)0;
    bool local_105 = (bool)0;

    uint _e5 = category_params.horizontal;
    bool horizontal_15 = (_e5 != 0u);
    float along_7 = (floor((horizontal_15 ? p_33.x : p_33.y)) + 0.5);
    float cross_2 = (horizontal_15 ? p_33.y : p_33.x);
    float2 a_26 = in_25.segment.xy;
    float2 b_24 = in_25.segment.zw;
    float lo_9 = min(a_26.x, b_24.x);
    float hi_9 = max(a_26.x, b_24.x);
    bool has_prev = (in_25.frame.z > 0.5);
    bool has_next = (in_25.frame.w > 0.5);
    bool a_end = !(has_prev);
    bool b_end = !(has_next);
    bool lo_end = ((a_26.x <= b_24.x) ? a_end : b_end);
    bool hi_end = ((a_26.x <= b_24.x) ? b_end : a_end);
    if ((along_7 >= lo_9)) {
        local_98 = (along_7 < hi_9);
    } else {
        local_98 = false;
    }
    bool inside_range = local_98;
    float margin_2 = ((width * 0.5) + 1.0);
    if (lo_end) {
        local_99 = (along_7 < lo_9);
    } else {
        local_99 = false;
    }
    bool _e59 = local_99;
    if (_e59) {
        local_100 = (along_7 >= (lo_9 - margin_2));
    } else {
        local_100 = false;
    }
    bool _e65 = local_100;
    if (!(_e65)) {
        if (hi_end) {
            local_102 = (along_7 >= hi_9);
        } else {
            local_102 = false;
        }
        bool _e73 = local_102;
        if (_e73) {
            local_103 = (along_7 < (hi_9 + margin_2));
        } else {
            local_103 = false;
        }
        bool _e79 = local_103;
        local_101 = _e79;
    } else {
        local_101 = true;
    }
    bool in_extension = local_101;
    if (!(inside_range)) {
        local_104 = !(in_extension);
    } else {
        local_104 = false;
    }
    bool _e87 = local_104;
    if (_e87) {
        return (0.0).xx;
    }
    float sign_ = in_25.frame.y;
    u = (cross_2 - in_25.frame.x);
    if ((sign_ != 0.0)) {
        float _e98 = u;
        u = (_e98 * sign_);
    } else {
        float _e100 = u;
        u = abs(_e100);
    }
    if (inside_range) {
        float span_5 = (b_24.x - a_26.x);
        if ((span_5 != 0.0)) {
            t_5 = clamp(((along_7 - a_26.x) / span_5), 0.0, 1.0);
        }
        float _e119 = t_5;
        float w = lerp(a_26.y, b_24.y, _e119);
        float slope = ((span_5 != 0.0) ? ((b_24.y - a_26.y) / span_5) : 0.0);
        float _e129 = u;
        float d_9 = ((_e129 - w) / sqrt((1.0 + (slope * slope))));
        fill = clamp((0.5 - d_9), 0.0, 1.0);
        if ((sign_ != 0.0)) {
            float _e143 = fill;
            float _e144 = u;
            fill = min(_e143, clamp((_e144 + 0.5), 0.0, 1.0));
        }
    }
    if (!((width > 0.0))) {
        float _e154 = fill;
        return float2(_e154, 0.0);
    }
    float _e157 = u;
    float2 q_10 = float2(along_7, _e157);
    const float _e159 = violin_edge_distance(q_10, a_26, b_24);
    d_4 = _e159;
    if (has_prev) {
        float _e161 = d_4;
        const float _e164 = violin_edge_distance(q_10, in_25.neighbours.xy, a_26);
        d_4 = min(_e161, _e164);
    } else {
        float _e166 = d_4;
        const float _e175 = violin_edge_distance(q_10, float2(a_26.x, ((sign_ != 0.0) ? 0.0 : -(a_26.y))), a_26);
        d_4 = min(_e166, _e175);
    }
    if (has_next) {
        float _e177 = d_4;
        const float _e180 = violin_edge_distance(q_10, b_24, in_25.neighbours.zw);
        d_4 = min(_e177, _e180);
    } else {
        float _e182 = d_4;
        const float _e191 = violin_edge_distance(q_10, float2(b_24.x, ((sign_ != 0.0) ? 0.0 : -(b_24.y))), b_24);
        d_4 = min(_e182, _e191);
    }
    if ((sign_ != 0.0)) {
        local_105 = inside_range;
    } else {
        local_105 = false;
    }
    bool _e198 = local_105;
    if (_e198) {
        float span_6 = (b_24.x - a_26.x);
        float t_11 = ((span_6 != 0.0) ? clamp(((along_7 - a_26.x) / span_6), 0.0, 1.0) : 0.0);
        if ((lerp(a_26.y, b_24.y, t_11) > 0.0)) {
            float _e217 = d_4;
            float _e218 = u;
            d_4 = min(_e217, abs(_e218));
        }
    }
    float _e225 = d_4;
    float ring_3 = clamp((((width * 0.5) + 0.5) - _e225), 0.0, 1.0);
    float _e230 = fill;
    return float2(max(_e230, ring_3), ring_3);
}

float violin_pick_half(uint h_9, uint g_1, float2 cursor)
{
    float u_1 = (float)0;
    ViolinPoint p_first = ConstructViolinPoint(false, 0.0, 0.0);
    ViolinPoint p_last = ConstructViolinPoint(false, 0.0, 0.0);
    uint k_20 = 0u;
    uint lo_3 = (uint)0;
    uint hi_3 = (uint)0;
    ViolinPoint a_11 = (ViolinPoint)0;
    ViolinPoint b_13 = (ViolinPoint)0;
    bool local_106 = (bool)0;
    bool local_107 = (bool)0;
    float t_6 = -1.0;
    bool local_108 = (bool)0;
    bool local_109 = (bool)0;
    bool local_110 = (bool)0;
    bool local_111 = (bool)0;
    float d_5 = (float)0;
    uint k_21 = 0u;
    bool local_112 = (bool)0;
    bool local_113 = (bool)0;
    bool local_114 = (bool)0;

    const ResolvedBarStyle _e3 = category_geometry_style();
    const ResolvedBarStyle _e4 = violin_style_over(_e3, h_9, g_1);
    const uint _e6 = violin_lane(h_9, VIOLIN_HALF_OFFSETS);
    const uint _e8 = violin_lane(h_9, VIOLIN_HALF_GROUPS);
    if ((g_1 >= _e8)) {
        return 1e30;
    }
    const uint _e11 = box_ragged_offset(_e6, g_1);
    const uint _e14 = box_ragged_offset(_e6, (g_1 + 1u));
    if ((_e14 < (_e11 + 2u))) {
        return 1e30;
    }
    uint _e21 = category_params.positions;
    const float2 _e22 = category_pair(_e21, g_1);
    const bool _e23 = category_finite(_e22);
    if (!(_e23)) {
        return 1e30;
    }
    const uint _e27 = violin_lane(h_9, VIOLIN_HALF_VALUES);
    const float2 _e28 = category_pair(_e27, _e11);
    const BoxLayout _e29 = box_slot(_e22, _e28, _e4);
    if (!(_e29.valid)) {
        return 1e30;
    }
    uint _e35 = category_params.horizontal;
    bool horizontal_16 = (_e35 != 0u);
    float along_8 = (horizontal_16 ? cursor.x : cursor.y);
    const float _e41 = violin_side_sign(h_9);
    u_1 = ((horizontal_16 ? cursor.y : cursor.x) - _e29.middle);
    if ((_e41 != 0.0)) {
        float _e50 = u_1;
        u_1 = (_e50 * _e41);
    } else {
        float _e52 = u_1;
        u_1 = abs(_e52);
    }
    uint2 loop_bound_22 = uint2(4294967295u, 4294967295u);
    bool loop_init_21 = true;
    while(true) {
        if (all(loop_bound_22 == uint2(0u, 0u))) { break; }
        loop_bound_22 -= uint2(loop_bound_22.y == 0u, 1u);
        if (!loop_init_21) {
            uint _e80 = k_20;
            k_20 = (_e80 + 1u);
        }
        loop_init_21 = false;
        uint _e66 = k_20;
        if ((_e66 < 2u)) {
        } else {
            break;
        }
        {
            uint _e71 = k_20;
            const ViolinPoint _e76 = violin_point(h_9, ((_e71 == 1u) ? (_e14 - 1u) : _e11), _e22, _e29.thickness);
            uint _e77 = k_20;
            if ((_e77 == 0u)) {
                p_first = _e76;
            } else {
                p_last = _e76;
            }
        }
    }
    bool _e84 = p_first.ok;
    bool _e87 = p_last.ok;
    if ((!(_e84) | !(_e87))) {
        return 1e30;
    }
    float _e92 = p_last.along;
    float _e94 = p_first.along;
    bool rising = (_e92 > _e94);
    lo_3 = _e11;
    hi_3 = (_e14 - 1u);
    ViolinPoint _e100 = p_first;
    a_11 = _e100;
    ViolinPoint _e102 = p_last;
    b_13 = _e102;
    uint2 loop_bound_23 = uint2(4294967295u, 4294967295u);
    while(true) {
        if (all(loop_bound_23 == uint2(0u, 0u))) { break; }
        loop_bound_23 -= uint2(loop_bound_23.y == 0u, 1u);
        uint _e104 = hi_3;
        uint _e105 = lo_3;
        if (((_e104 - _e105) <= 1u)) {
            break;
        }
        uint _e109 = lo_3;
        uint _e110 = hi_3;
        uint _e111 = lo_3;
        uint mid_2 = (_e109 + naga_div((_e110 - _e111), 2u));
        const ViolinPoint _e117 = violin_point(h_9, mid_2, _e22, _e29.thickness);
        bool before = (rising ? (_e117.along <= along_8) : (_e117.along >= along_8));
        if (_e117.ok) {
            local_106 = before;
        } else {
            local_106 = false;
        }
        bool _e127 = local_106;
        if (_e127) {
            lo_3 = mid_2;
            a_11 = _e117;
        } else {
            hi_3 = mid_2;
            b_13 = _e117;
        }
    }
    bool _e129 = a_11.ok;
    if (!(!(_e129))) {
        bool _e135 = b_13.ok;
        local_107 = !(_e135);
    } else {
        local_107 = true;
    }
    bool _e138 = local_107;
    if (_e138) {
        return 1e30;
    }
    float _e141 = b_13.along;
    float _e143 = a_11.along;
    float span_7 = (_e141 - _e143);
    if ((span_7 != 0.0)) {
        float _e150 = a_11.along;
        t_6 = ((along_8 - _e150) / span_7);
    }
    float _e153 = t_6;
    if ((_e153 >= 0.0)) {
        float _e158 = t_6;
        local_108 = (_e158 <= 1.0);
    } else {
        local_108 = false;
    }
    bool _e162 = local_108;
    if (_e162) {
        float _e165 = u_1;
        float _e167 = a_11.width;
        float _e169 = b_13.width;
        float _e170 = t_6;
        local_109 = (_e165 <= lerp(_e167, _e169, _e170));
    } else {
        local_109 = false;
    }
    bool _e174 = local_109;
    if (_e174) {
        if (!((_e41 == 0.0))) {
            float _e182 = u_1;
            local_111 = (_e182 >= 0.0);
        } else {
            local_111 = true;
        }
        bool _e186 = local_111;
        local_110 = _e186;
    } else {
        local_110 = false;
    }
    bool _e188 = local_110;
    if (_e188) {
        return 0.0;
    }
    float _e190 = u_1;
    float2 q_11 = float2(along_8, _e190);
    float _e193 = a_11.along;
    float _e195 = a_11.width;
    float2 pa_1 = float2(_e193, _e195);
    float _e198 = b_13.along;
    float _e200 = b_13.width;
    float2 pb = float2(_e198, _e200);
    const float _e202 = violin_edge_distance(q_11, pa_1, pb);
    d_5 = _e202;
    uint2 loop_bound_24 = uint2(4294967295u, 4294967295u);
    bool loop_init_22 = true;
    while(true) {
        if (all(loop_bound_24 == uint2(0u, 0u))) { break; }
        loop_bound_24 -= uint2(loop_bound_24.y == 0u, 1u);
        if (!loop_init_22) {
            uint _e249 = k_21;
            k_21 = (_e249 + 1u);
        }
        loop_init_22 = false;
        uint _e206 = k_21;
        if ((_e206 < 2u)) {
        } else {
            break;
        }
        {
            uint _e209 = k_21;
            bool before_1 = (_e209 == 0u);
            float2 end_point = (before_1 ? pa_1 : pb);
            uint _e213 = lo_3;
            uint _e217 = lo_3;
            if ((before_1 ? (_e217 > _e11) : ((_e213 + 2u) < _e14))) {
                uint _e220 = lo_3;
                uint _e223 = lo_3;
                const ViolinPoint _e228 = violin_point(h_9, (before_1 ? (_e223 - 1u) : (_e220 + 2u)), _e22, _e29.thickness);
                if (_e228.ok) {
                    float2 pn = float2(_e228.along, _e228.width);
                    float _e233 = d_5;
                    const float _e236 = violin_edge_distance(q_11, (before_1 ? pn : end_point), (before_1 ? end_point : pn));
                    d_5 = min(_e233, _e236);
                }
            } else {
                float2 cap_2 = float2(end_point.x, ((_e41 != 0.0) ? 0.0 : -(end_point.y)));
                float _e246 = d_5;
                const float _e247 = violin_edge_distance(q_11, cap_2, end_point);
                d_5 = min(_e246, _e247);
            }
        }
    }
    if ((_e41 != 0.0)) {
        float _e256 = t_6;
        local_112 = (_e256 >= 0.0);
    } else {
        local_112 = false;
    }
    bool _e260 = local_112;
    if (_e260) {
        float _e263 = t_6;
        local_113 = (_e263 <= 1.0);
    } else {
        local_113 = false;
    }
    bool _e267 = local_113;
    if (_e267) {
        float _e271 = a_11.width;
        float _e273 = b_13.width;
        float _e274 = t_6;
        local_114 = (lerp(_e271, _e273, _e274) > 0.0);
    } else {
        local_114 = false;
    }
    bool _e279 = local_114;
    if (_e279) {
        float _e280 = d_5;
        float _e281 = u_1;
        d_5 = min(_e280, abs(_e281));
    }
    float outline_3 = (max(_e4.border_width_px, 0.0) * 0.5);
    float _e289 = d_5;
    return max((_e289 - outline_3), 0.0);
}

DataPickCandidate violin_pick_row(uint g_2)
{
    float best_13 = 1e30;
    uint best_half = 0u;
    uint h_10 = 0u;
    bool local_115 = (bool)0;
    bool local_116 = (bool)0;

    float4 _e3 = data_pick_query.cursor_ndc_t;
    const float2 _e5 = category_px(_e3.xy);
    uint halves = asuint(category_lanes.Load(0));
    uint2 loop_bound_25 = uint2(4294967295u, 4294967295u);
    bool loop_init_23 = true;
    while(true) {
        if (all(loop_bound_25 == uint2(0u, 0u))) { break; }
        loop_bound_25 -= uint2(loop_bound_25.y == 0u, 1u);
        if (!loop_init_23) {
            uint _e22 = h_10;
            h_10 = (_e22 + 1u);
        }
        loop_init_23 = false;
        uint _e15 = h_10;
        if ((_e15 < halves)) {
        } else {
            break;
        }
        {
            uint _e17 = h_10;
            const float _e18 = violin_pick_half(_e17, g_2, _e5);
            float _e19 = best_13;
            if ((_e18 <= _e19)) {
                best_13 = _e18;
                uint _e21 = h_10;
                best_half = _e21;
            }
        }
    }
    float _e25 = best_13;
    const bool _e26 = data_pick_finite(_e25);
    if (!(!(_e26))) {
        float _e34 = data_pick_query.limits.x;
        const bool _e35 = data_pick_finite(_e34);
        local_115 = !(_e35);
    } else {
        local_115 = true;
    }
    bool _e38 = local_115;
    if (!(_e38)) {
        float _e42 = best_13;
        float _e46 = data_pick_query.limits.x;
        local_116 = (_e42 > max(_e46, 0.0));
    } else {
        local_116 = true;
    }
    bool _e51 = local_116;
    if (_e51) {
        const DataPickCandidate _e52 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_15 = _e52;
        return datapickcandidate_15;
    }
    uint _e53 = best_half;
    const uint _e55 = violin_lane(_e53, VIOLIN_HALF_SIDE);
    uint _e60 = data_pick_query.data.y;
    float _e63 = best_13;
    const DataPickCandidate datapickcandidate_16 = ConstructDataPickCandidate(1u, _e60, DATA_PICK_KIND_HISTOGRAM_BIN, g_2, _e55, 0u, _e63, g_2);
    return datapickcandidate_16;
}

BarStyleSlot box_points_slot()
{
    uint _e2 = bar_style_meta.style_count;
    if ((_e2 > 0u)) {
        BarStyleSlot _e7 = ConstructBarStyleSlot(asfloat(bar_style_slots.Load4(0+0)), asfloat(bar_style_slots.Load4(0+16)), asfloat(bar_style_slots.Load4(0+32)), asfloat(bar_style_slots.Load4(0+48)), asfloat(bar_style_slots.Load4(0+64)));
        const BarStyleSlot barstyleslot_2 = _e7;
        return barstyleslot_2;
    }
    const BarStyleSlot barstyleslot_3 = ConstructBarStyleSlot((0.0).xxxx, (0.0).xxxx, (0.0).xxxx, (0.0).xxxx, (0.0).xxxx);
    return barstyleslot_3;
}

BoxRawPoint box_raw_point(uint i_16)
{
    BoxRawPoint out_31 = (BoxRawPoint)0;
    bool local_117 = (bool)0;
    bool local_118 = (bool)0;
    bool local_119 = (bool)0;

    out_31.valid = false;
    uint _e6 = category_params.count;
    if ((i_16 >= _e6)) {
        BoxRawPoint _e8 = out_31;
        const BoxRawPoint boxrawpoint = _e8;
        return boxrawpoint;
    }
    uint _e11 = category_params.positions;
    const float2 _e12 = category_pair(_e11, i_16);
    uint _e15 = asuint(category_lanes.Load(0));
    const float2 _e16 = category_pair(_e15, i_16);
    const bool _e17 = category_finite(_e12);
    if (!(!(_e17))) {
        const bool _e22 = category_finite(_e16);
        local_117 = !(_e22);
    } else {
        local_117 = true;
    }
    bool _e25 = local_117;
    if (_e25) {
        BoxRawPoint _e26 = out_31;
        const BoxRawPoint boxrawpoint_1 = _e26;
        return boxrawpoint_1;
    }
    const BarStyleSlot _e27 = box_points_slot();
    const ResolvedBarStyle _e28 = category_geometry_style();
    const BoxLayout _e29 = box_slot(_e12, _e16, _e28);
    const float _e30 = box_along(_e12, _e16);
    if (!(!(_e29.valid))) {
        const bool _e36 = bar_finite(_e30);
        local_118 = !(_e36);
    } else {
        local_118 = true;
    }
    bool _e39 = local_118;
    if (!(_e39)) {
        local_119 = !((_e27.finish.x > 0.0));
    } else {
        local_119 = true;
    }
    bool _e49 = local_119;
    if (_e49) {
        BoxRawPoint _e50 = out_31;
        const BoxRawPoint boxrawpoint_2 = _e50;
        return boxrawpoint_2;
    }
    uint _e59 = category_params.seed;
    uint _e62 = category_params.horizontal;
    const float _e65 = category_jitter_cross(_e29.middle, _e29.thickness, _e27.finish.z, _e27.finish.y, i_16, _e59, (_e62 != 0u));
    const float2 _e67 = box_point(_e65, _e30);
    out_31.centre = _e67;
    out_31.radius = _e27.finish.x;
    uint code = naga_f2u32(round(max(_e27.finish.w, 0.0)));
    out_31.filled = (code >= 100u);
    out_31.shape = naga_mod(code, 100u);
    const bool _e84 = bar_finite(_e65);
    out_31.valid = _e84;
    BoxRawPoint _e85 = out_31;
    const BoxRawPoint boxrawpoint_3 = _e85;
    return boxrawpoint_3;
}

BoxPointVsOut box_point_vertex(uint vi_24, BoxRawPoint m_5, float4 color_6, float ring)
{
    BoxPointVsOut out_32 = (BoxPointVsOut)0;

    out_32.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_32.local = (0.0).xx;
    out_32.marker = float4(m_5.centre, m_5.radius, float(m_5.shape));
    out_32.fill = color_6;
    out_32.metrics = float4((m_5.filled ? 1.0 : 0.0), ring, 0.0, 0.0);
    if (!(m_5.valid)) {
        BoxPointVsOut _e31 = out_32;
        const BoxPointVsOut boxpointvsout = _e31;
        return boxpointvsout;
    }
    float reach_2 = (((m_5.radius * 1.6) + ring) + QUAD_MARGIN_PX);
    const float2 _e46 = box_quad_corner(vi_24, float4((m_5.centre - (reach_2).xx), (m_5.centre + (reach_2).xx)), 0.0);
    out_32.local = _e46;
    const float4 _e49 = box_px_to_clip(_e46);
    out_32.pos = _e49;
    BoxPointVsOut _e50 = out_32;
    const BoxPointVsOut boxpointvsout_1 = _e50;
    return boxpointvsout_1;
}

float box_point_distance(BoxPointVsOut in_26)
{
    uint shape_4 = naga_f2u32(in_26.marker.w);
    bool filled_3 = (in_26.metrics.x > 0.5);
    float2 local_222 = ((in_26.local - in_26.marker.xy) * float2(1.0, -1.0));
    const float _e18 = visual_shape_radius(shape_4, in_26.marker.z);
    const float _e19 = shape_distance(shape_4, local_222, _e18, filled_3);
    return _e19;
}

float2 bar_baseline()
{
    float _e4 = style.dash[1].x;
    float _e9 = style.dash[1].y;
    return float2(_e4, _e9);
}

float4 bar_outer_ndc_values(float2 edge_lo, float2 edge_hi, float2 value, float2 base_12, bool horizontal_1, float gap_px_1, float width_ratio_1)
{
    float2 a_12 = (float2)0;
    float2 b_14 = (float2)0;
    float2 lo_4 = (float2)0;
    float2 hi_4 = (float2)0;

    Transform tf_3 = transform;
    if (horizontal_1) {
        const float2 _e11 = data_to_ndc(tf_3, base_12, edge_lo);
        a_12 = _e11;
        const float2 _e12 = data_to_ndc(tf_3, value, edge_hi);
        b_14 = _e12;
    } else {
        const float2 _e13 = data_to_ndc(tf_3, edge_lo, base_12);
        a_12 = _e13;
        const float2 _e14 = data_to_ndc(tf_3, edge_hi, value);
        b_14 = _e14;
    }
    float2 _e15 = a_12;
    float2 _e16 = b_14;
    lo_4 = min(_e15, _e16);
    float2 _e19 = a_12;
    float2 _e20 = b_14;
    hi_4 = max(_e19, _e20);
    float ratio = clamp(width_ratio_1, 0.0, 1.0);
    if (horizontal_1) {
        float _e27 = hi_4.y;
        float _e29 = lo_4.y;
        float d_10 = (((_e27 - _e29) * (1.0 - ratio)) * 0.5);
        float _e38 = lo_4.y;
        lo_4.y = (_e38 + d_10);
        float _e42 = hi_4.y;
        hi_4.y = (_e42 - d_10);
    } else {
        float _e45 = hi_4.x;
        float _e47 = lo_4.x;
        float d_11 = (((_e45 - _e47) * (1.0 - ratio)) * 0.5);
        float _e56 = lo_4.x;
        lo_4.x = (_e56 + d_11);
        float _e60 = hi_4.x;
        hi_4.x = (_e60 - d_11);
    }
    float half_gap_px = (max(gap_px_1, 0.0) * 0.5);
    if (horizontal_1) {
        float _e67 = hi_4.y;
        float _e69 = lo_4.y;
        float span_8 = (_e67 - _e69);
        float _e74 = transform.pixel_to_ndc.y;
        float min_visible_span = min(span_8, _e74);
        float max_inset = max(((span_8 - min_visible_span) * 0.5), 0.0);
        float _e84 = transform.pixel_to_ndc.y;
        float d_12 = min((half_gap_px * _e84), max_inset);
        float _e89 = lo_4.y;
        lo_4.y = (_e89 + d_12);
        float _e93 = hi_4.y;
        hi_4.y = (_e93 - d_12);
    } else {
        float _e96 = hi_4.x;
        float _e98 = lo_4.x;
        float span_9 = (_e96 - _e98);
        float _e103 = transform.pixel_to_ndc.x;
        float min_visible_span_1 = min(span_9, _e103);
        float max_inset_1 = max(((span_9 - min_visible_span_1) * 0.5), 0.0);
        float _e113 = transform.pixel_to_ndc.x;
        float d_13 = min((half_gap_px * _e113), max_inset_1);
        float _e118 = lo_4.x;
        lo_4.x = (_e118 + d_13);
        float _e122 = hi_4.x;
        hi_4.x = (_e122 - d_13);
    }
    float2 _e124 = lo_4;
    float2 _e125 = hi_4;
    return float4(_e124, _e125);
}

uint2 bar_envelope_columns(float2 edge_lo_1, float2 edge_hi_1, float2 value_1, bool horizontal_2, float width_ratio_2, float pixels_3)
{
    bool local_120 = (bool)0;
    bool local_121 = (bool)0;
    bool local_122 = (bool)0;
    bool local_123 = (bool)0;
    bool local_124 = (bool)0;
    bool local_125 = (bool)0;
    bool local_126 = (bool)0;
    uint end_3 = (uint)0;
    bool local_127 = (bool)0;
    bool local_128 = (bool)0;

    const bool _e7 = bar_finite(edge_lo_1.x);
    if (!(!(_e7))) {
        const bool _e13 = bar_finite(edge_lo_1.y);
        local_120 = !(_e13);
    } else {
        local_120 = true;
    }
    bool _e16 = local_120;
    if (!(_e16)) {
        const bool _e21 = bar_finite(edge_hi_1.x);
        local_121 = !(_e21);
    } else {
        local_121 = true;
    }
    bool _e24 = local_121;
    if (!(_e24)) {
        const bool _e29 = bar_finite(edge_hi_1.y);
        local_122 = !(_e29);
    } else {
        local_122 = true;
    }
    bool _e32 = local_122;
    if (!(_e32)) {
        const bool _e37 = bar_finite(value_1.x);
        local_123 = !(_e37);
    } else {
        local_123 = true;
    }
    bool _e40 = local_123;
    if (!(_e40)) {
        const bool _e45 = bar_finite(value_1.y);
        local_124 = !(_e45);
    } else {
        local_124 = true;
    }
    bool _e48 = local_124;
    if (_e48) {
        return (0u).xx;
    }
    const float4 _e55 = bar_outer_ndc_values(edge_lo_1, edge_hi_1, value_1, (0.0).xx, horizontal_2, 0.0, 1.0);
    float low_2 = (horizontal_2 ? _e55.y : _e55.x);
    float high_1 = (horizontal_2 ? _e55.w : _e55.z);
    float _e65 = transform.pixel_to_ndc.x;
    float _e69 = transform.pixel_to_ndc.y;
    float pixel = (horizontal_2 ? _e69 : _e65);
    float width_3 = ((high_1 - low_2) / pixel);
    if ((width_3 >= 0.0)) {
        local_125 = (width_3 < 1.0);
    } else {
        local_125 = false;
    }
    bool _e80 = local_125;
    if (!(!(_e80))) {
        local_126 = all((edge_lo_1 == edge_hi_1));
    } else {
        local_126 = true;
    }
    bool _e88 = local_126;
    if (_e88) {
        return (0u).xx;
    }
    if ((width_ratio_2 <= 0.0)) {
        return (0u).xx;
    }
    uint start_4 = naga_f2u32(clamp(floor(((low_2 + 1.0) / pixel)), 0.0, pixels_3));
    end_3 = naga_f2u32(clamp(ceil(((high_1 + 1.0) / pixel)), 0.0, pixels_3));
    if ((high_1 == low_2)) {
        local_127 = (low_2 >= -1.0);
    } else {
        local_127 = false;
    }
    bool _e116 = local_127;
    if (_e116) {
        local_128 = (low_2 < 1.0);
    } else {
        local_128 = false;
    }
    bool _e122 = local_128;
    if (_e122) {
        end_3 = min((start_4 + 1u), naga_f2u32(pixels_3));
    }
    uint _e127 = end_3;
    return uint2(start_4, max(_e127, start_4));
}

float2 bar_envelope_magnitude(float2 value_2, float2 b_15, bool horizontal_3)
{
    Transform tf_4 = transform;
    const float2 _e7 = data_to_ndc(tf_4, (0.0).xx, b_15);
    const float2 _e11 = data_to_ndc(tf_4, b_15, (0.0).xx);
    float base_16 = (horizontal_3 ? _e11.x : _e7.y);
    const float2 _e16 = data_to_ndc(tf_4, (0.0).xx, value_2);
    const float2 _e20 = data_to_ndc(tf_4, value_2, (0.0).xx);
    float top_1 = (horizontal_3 ? _e20.x : _e16.y);
    return float2(min(base_16, top_1), max(base_16, top_1));
}

float4 bar_envelope_rect(uint2 columns, float2 value_3, float2 base_13, bool horizontal_4)
{
    float _e7 = transform.pixel_to_ndc.x;
    float _e11 = transform.pixel_to_ndc.y;
    float pixel_1 = (horizontal_4 ? _e11 : _e7);
    float2 along_9 = float2((-1.0 + (float(columns.x) * pixel_1)), (-1.0 + (float(columns.y) * pixel_1)));
    const float2 _e24 = bar_envelope_magnitude(value_3, base_13, horizontal_4);
    if (horizontal_4) {
        return float4(_e24.x, along_9.x, _e24.y, along_9.y);
    }
    return float4(along_9.x, _e24.x, along_9.y, _e24.y);
}

float bar_panel_columns(bool horizontal_5)
{
    float _e4 = transform.pixel_to_ndc.x;
    float _e8 = transform.pixel_to_ndc.y;
    float pixel_2 = (horizontal_5 ? _e8 : _e4);
    return round((2.0 / pixel_2));
}

float4 bar_outer_ndc(VsIn in_27, bool horizontal_6, float gap_px_2, float width_ratio_3)
{
    const float2 _e7 = bar_baseline();
    const float4 _e8 = bar_outer_ndc_values(in_27.edge_lo, in_27.edge_hi, in_27.value, _e7, horizontal_6, gap_px_2, width_ratio_3);
    return _e8;
}

float4 bar_inner_ndc(float4 outer, float border_width_px)
{
    float2 _e6 = transform.pixel_to_ndc;
    float2 border = (max(border_width_px, 0.0) * _e6);
    float2 half_span = ((outer.zw - outer.xy) * 0.5);
    float2 inset = min(border, half_span);
    return float4((outer.xy + inset), (outer.zw - inset));
}

float4 bar_segment_rect(uint seg_1, float4 outer_1, float4 inner)
{
    if ((seg_1 == 0u)) {
        return inner;
    } else {
        if ((seg_1 == 1u)) {
            return float4(outer_1.x, outer_1.y, inner.x, outer_1.w);
        } else {
            if ((seg_1 == 2u)) {
                return float4(inner.z, outer_1.y, outer_1.z, outer_1.w);
            } else {
                if ((seg_1 == 3u)) {
                    return float4(inner.x, outer_1.y, inner.z, inner.y);
                }
            }
        }
    }
    return float4(inner.x, inner.w, inner.z, outer_1.w);
}

ResolvedBarStyle base_bar_style()
{
    float4 _e2 = style.color_premul;
    float4 _e6 = style.dash[0];
    float _e9 = style.line_width_px;
    float _e14 = style.cap_half_px;
    float _e19 = style.cap_width_px;
    const ResolvedBarStyle resolvedbarstyle_11 = ConstructResolvedBarStyle(_e2, _e6, max(_e9, 0.0), max(_e14, 0.0), clamp(_e19, 0.0, 1.0), (0.0).xxxx, (0.0).xxxx);
    return resolvedbarstyle_11;
}

VsOut bar_vertex(VsIn in_28, ResolvedBarStyle resolved_12)
{
    VsOut out_33 = (VsOut)0;
    bool local_129 = (bool)0;
    bool local_130 = (bool)0;
    uint corner_map_4[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    uint seg_2 = naga_div(in_28.vi, 6u);
    uint _e7 = style.shape_id;
    bool horizontal_17 = (_e7 == BAR_ORIENT_HORIZONTAL);
    out_33.color_premul = ((seg_2 == 0u) ? resolved_12.fill_color_premul : resolved_12.border_color_premul);
    const float4 _e19 = bar_outer_ndc(in_28, horizontal_17, 0.0, 1.0);
    float _e26 = transform.pixel_to_ndc.x;
    float _e34 = transform.pixel_to_ndc.y;
    float span_px = (horizontal_17 ? ((_e19.w - _e19.y) / _e34) : ((_e19.z - _e19.x) / _e26));
    if ((span_px > 0.0)) {
        local_129 = (span_px < 1.0);
    } else {
        local_129 = false;
    }
    bool _e44 = local_129;
    if (_e44) {
        out_33.pos = float4(0.0, 0.0, 0.0, 1.0);
        VsOut _e51 = out_33;
        const VsOut vsout = _e51;
        return vsout;
    }
    const float4 _e54 = bar_outer_ndc(in_28, horizontal_17, resolved_12.gap_px, resolved_12.width_ratio);
    if (!(!((_e54.z > _e54.x)))) {
        local_130 = !((_e54.w > _e54.y));
    } else {
        local_130 = true;
    }
    bool _e67 = local_130;
    if (_e67) {
        out_33.pos = float4(_e54.xy, 0.0, 1.0);
        VsOut _e73 = out_33;
        const VsOut vsout_1 = _e73;
        return vsout_1;
    }
    const float4 _e75 = bar_inner_ndc(_e54, resolved_12.border_width_px);
    const float4 _e76 = bar_segment_rect(seg_2, _e54, _e75);
    uint corner_3 = corner_map_4[min(uint(naga_mod(in_28.vi, 6u)), 5u)];
    float x_5 = (((corner_3 & 1u) != 0u) ? _e76.z : _e76.x);
    float y_3 = ((corner_3 >= 2u) ? _e76.w : _e76.y);
    out_33.pos = float4(x_5, y_3, 0.0, 1.0);
    VsOut _e106 = out_33;
    const VsOut vsout_2 = _e106;
    return vsout_2;
}

bool envelope_better(uint candidate_1, uint incumbent_1)
{
    bool local_131 = (bool)0;
    bool local_132 = (bool)0;
    bool local_133 = (bool)0;
    bool local_134 = (bool)0;

    if ((incumbent_1 == 0u)) {
        return true;
    }
    uint _e8 = envelope_params.values;
    float2 a_27 = asfloat(envelope_pool.Load2(((_e8 + candidate_1) - 1u)*8));
    uint _e17 = envelope_params.values;
    float2 b_25 = asfloat(envelope_pool.Load2(((_e17 + incumbent_1) - 1u)*8));
    if (!((a_27.x > b_25.x))) {
        if ((a_27.x == b_25.x)) {
            if (!((a_27.y > b_25.y))) {
                if ((a_27.y == b_25.y)) {
                    local_134 = (candidate_1 < incumbent_1);
                } else {
                    local_134 = false;
                }
                bool _e47 = local_134;
                local_133 = _e47;
            } else {
                local_133 = true;
            }
            bool _e49 = local_133;
            local_132 = _e49;
        } else {
            local_132 = false;
        }
        bool _e51 = local_132;
        local_131 = _e51;
    } else {
        local_131 = true;
    }
    bool _e53 = local_131;
    return _e53;
}

uint data_pick_ordered_bits(float v_11)
{
    uint bits = asuint(v_11);
    return (((bits & 2147483648u) != 0u) ? ~(bits) : (bits | 2147483648u));
}

float2 data_pick_pair(uint base_14, uint index_3)
{
    uint lane_1 = (base_14 + (index_3 * 2u));
    float _e7 = asfloat(data_pick_pool.Load(lane_1*4));
    float _e12 = asfloat(data_pick_pool.Load((lane_1 + 1u)*4));
    return float2(_e7, _e12);
}

DataPickCandidate data_pick_bar(uint bin_index)
{
    bool local_135 = (bool)0;
    bool local_136 = (bool)0;
    float4 outer_2 = (float4)0;
    bool local_137 = (bool)0;
    bool local_138 = (bool)0;
    bool local_139 = (bool)0;
    bool local_140 = (bool)0;

    uint _e4 = data_pick_query.bases.x;
    const float2 _e5 = data_pick_pair(_e4, bin_index);
    uint _e9 = data_pick_query.bases.x;
    const float2 _e12 = data_pick_pair(_e9, (bin_index + 1u));
    uint _e16 = data_pick_query.bases.y;
    const float2 _e17 = data_pick_pair(_e16, bin_index);
    const bool _e19 = data_pick_finite(_e5.x);
    const bool _e21 = data_pick_finite(_e5.y);
    const bool _e23 = data_pick_finite(_e12.x);
    const bool _e25 = data_pick_finite(_e12.y);
    if (!(!(all(bool4(_e19, _e21, _e23, _e25))))) {
        const bool _e33 = data_pick_finite(_e17.x);
        local_135 = !(_e33);
    } else {
        local_135 = true;
    }
    bool _e36 = local_135;
    if (!(_e36)) {
        const bool _e41 = data_pick_finite(_e17.y);
        local_136 = !(_e41);
    } else {
        local_136 = true;
    }
    bool _e44 = local_136;
    if (_e44) {
        const DataPickCandidate _e45 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_17 = _e45;
        return datapickcandidate_17;
    }
    float _e53 = data_pick_query.limits.y;
    float _e57 = data_pick_query.limits.z;
    uint _e67 = data_pick_query.bases.z;
    const ResolvedBarStyle _e69 = resolve_bar_style(ConstructResolvedBarStyle((0.0).xxxx, (0.0).xxxx, 0.0, _e53, _e57, (0.0).xxxx, (0.0).xxxx), (bin_index + _e67));
    uint _e73 = data_pick_query.data.w;
    bool horizontal_18 = (_e73 == BAR_ORIENT_HORIZONTAL);
    const float _e77 = bar_panel_columns(horizontal_18);
    const uint2 _e78 = bar_envelope_columns(_e5, _e12, _e17, horizontal_18, _e69.width_ratio, _e77);
    bool envelope = (_e78.y > _e78.x);
    float4 _e84 = data_pick_query.baseline;
    const float4 _e88 = bar_outer_ndc_values(_e5, _e12, _e17, _e84.xy, horizontal_18, _e69.gap_px, _e69.width_ratio);
    outer_2 = _e88;
    if (envelope) {
        float4 _e92 = data_pick_query.baseline;
        const float4 _e94 = bar_envelope_rect(_e78, _e17, _e92.xy, horizontal_18);
        outer_2 = _e94;
    }
    float _e96 = outer_2.x;
    const bool _e97 = data_pick_finite(_e96);
    float _e99 = outer_2.y;
    const bool _e100 = data_pick_finite(_e99);
    float _e102 = outer_2.z;
    const bool _e103 = data_pick_finite(_e102);
    float _e105 = outer_2.w;
    const bool _e106 = data_pick_finite(_e105);
    if (!(!(all(bool4(_e97, _e100, _e103, _e106))))) {
        float _e114 = outer_2.z;
        float _e116 = outer_2.x;
        local_137 = !((_e114 > _e116));
    } else {
        local_137 = true;
    }
    bool _e120 = local_137;
    if (!(_e120)) {
        float _e125 = outer_2.w;
        float _e127 = outer_2.y;
        local_138 = !((_e125 > _e127));
    } else {
        local_138 = true;
    }
    bool _e131 = local_138;
    if (_e131) {
        const DataPickCandidate _e132 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_18 = _e132;
        return datapickcandidate_18;
    }
    float4 _e135 = data_pick_query.cursor_ndc_t;
    float2 cursor_1 = _e135.xy;
    float4 _e137 = outer_2;
    float4 _e140 = outer_2;
    float2 outside_ndc = max(max((_e137.xy - cursor_1), (cursor_1 - _e140.zw)), (0.0).xx);
    float2 _e149 = transform.pixel_to_ndc;
    float2 outside_px = (outside_ndc / _e149);
    float distance_px_1 = length(outside_px);
    const bool _e152 = data_pick_finite(distance_px_1);
    if (!(!(_e152))) {
        float _e160 = data_pick_query.limits.x;
        const bool _e161 = data_pick_finite(_e160);
        local_139 = !(_e161);
    } else {
        local_139 = true;
    }
    bool _e164 = local_139;
    if (!(_e164)) {
        float _e171 = data_pick_query.limits.x;
        local_140 = (distance_px_1 > max(_e171, 0.0));
    } else {
        local_140 = true;
    }
    bool _e176 = local_140;
    if (_e176) {
        const DataPickCandidate _e177 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_19 = _e177;
        return datapickcandidate_19;
    }
    uint _e182 = data_pick_query.data.y;
    uint _e187 = data_pick_query.bases.z;
    const uint _e191 = data_pick_ordered_bits(_e17.x);
    uint _e199 = data_pick_query.bases.z;
    const DataPickCandidate datapickcandidate_20 = ConstructDataPickCandidate(1u, _e182, DATA_PICK_KIND_HISTOGRAM_BIN, (bin_index + _e187), (envelope ? _e191 : 0u), (envelope ? DATA_PICK_ENVELOPE : 0u), distance_px_1, (bin_index + _e199));
    return datapickcandidate_20;
}

VsOut bar_selection_vertex(VsIn in_29, ResolvedBarStyle resolved_13)
{
    float4 outer_3 = (float4)0;
    VsOut out_34 = (VsOut)0;
    bool local_141 = (bool)0;
    uint corner_map_5[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    uint _e4 = style.shape_id;
    bool horizontal_19 = (_e4 == BAR_ORIENT_HORIZONTAL);
    const float4 _e9 = bar_outer_ndc(in_29, horizontal_19, resolved_13.gap_px, resolved_13.width_ratio);
    outer_3 = _e9;
    const float _e15 = bar_panel_columns(horizontal_19);
    const uint2 _e16 = bar_envelope_columns(in_29.edge_lo, in_29.edge_hi, in_29.value, horizontal_19, resolved_13.width_ratio, _e15);
    if ((_e16.y > _e16.x)) {
        const float2 _e21 = bar_baseline();
        const float4 _e22 = bar_envelope_rect(_e16, in_29.value, _e21, horizontal_19);
        outer_3 = _e22;
    }
    float4 _e27 = style.color_premul;
    out_34.color_premul = _e27;
    float _e29 = outer_3.z;
    float _e31 = outer_3.x;
    if (!(!((_e29 > _e31)))) {
        float _e38 = outer_3.w;
        float _e40 = outer_3.y;
        local_141 = !((_e38 > _e40));
    } else {
        local_141 = true;
    }
    bool _e44 = local_141;
    if (_e44) {
        float4 _e46 = outer_3;
        out_34.pos = float4(_e46.xy, 0.0, 1.0);
        VsOut _e51 = out_34;
        const VsOut vsout_3 = _e51;
        return vsout_3;
    }
    float _e54 = style.line_width_px;
    float2 _e59 = transform.pixel_to_ndc;
    float2 border_1 = (max(_e54, 0.0) * _e59);
    float4 _e61 = outer_3;
    float4 _e63 = outer_3;
    float2 inset_1 = min(border_1, ((_e61.zw - _e63.xy) * 0.5));
    float4 _e69 = outer_3;
    float4 _e72 = outer_3;
    float4 inner_1 = float4((_e69.xy + inset_1), (_e72.zw - inset_1));
    uint segment_4 = (naga_div(in_29.vi, 6u) + 1u);
    float4 _e81 = outer_3;
    const float4 _e82 = bar_segment_rect(segment_4, _e81, inner_1);
    uint corner_4 = corner_map_5[min(uint(naga_mod(in_29.vi, 6u)), 5u)];
    float x_6 = (((corner_4 & 1u) != 0u) ? _e82.z : _e82.x);
    float y_4 = ((corner_4 >= 2u) ? _e82.w : _e82.y);
    out_34.pos = float4(x_6, y_4, 0.0, 1.0);
    VsOut _e112 = out_34;
    const VsOut vsout_4 = _e112;
    return vsout_4;
}

LabelOut label_quad_hidden()
{
    LabelOut out_35 = (LabelOut)0;

    out_35.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_35.uv = float2(0.0, 0.0);
    LabelOut _e11 = out_35;
    const LabelOut labelout = _e11;
    return labelout;
}

LabelOut label_quad(Transform t_7, LabelParams lp, uint vid_1, ContourLabelFrame frame, uint a_level, float a_width_px, bool texel_exact)
{
    float2 corners_1[6] = Constructarray6_float2_(float2(-0.5, -0.5), float2(0.5, -0.5), float2(-0.5, 0.5), float2(0.5, -0.5), float2(0.5, 0.5), float2(-0.5, 0.5));
    bool local_142 = (bool)0;
    bool local_143 = (bool)0;
    bool local_144 = (bool)0;
    bool local_145 = (bool)0;
    bool local_146 = (bool)0;
    bool local_147 = (bool)0;
    LabelOut out_36 = (LabelOut)0;

    float2 corner_5 = corners_1[min(uint(naga_mod(vid_1, 6u)), 5u)];
    if (!((a_level >= lp.level_count))) {
        local_142 = (lp.atlas_w <= 0.0);
    } else {
        local_142 = true;
    }
    bool _e40 = local_142;
    if (!(_e40)) {
        local_143 = (lp.atlas_h <= 0.0);
    } else {
        local_143 = true;
    }
    bool _e48 = local_143;
    if (!(_e48)) {
        local_144 = (lp.columns == 0u);
    } else {
        local_144 = true;
    }
    bool _e56 = local_144;
    if (!(_e56)) {
        local_145 = (lp.rows == 0u);
    } else {
        local_145 = true;
    }
    bool _e64 = local_145;
    if (_e64) {
        const LabelOut _e65 = label_quad_hidden();
        const LabelOut labelout_1 = _e65;
        return labelout_1;
    }
    float cell_h = (lp.cell_stride_h - (2.0 * lp.gutter));
    uint column = naga_mod(a_level, lp.columns);
    uint row_46 = naga_div(a_level, lp.columns);
    if (!((a_width_px <= 0.0))) {
        local_146 = (cell_h <= 0.0);
    } else {
        local_146 = true;
    }
    bool _e83 = local_146;
    if (!(_e83)) {
        local_147 = (row_46 >= lp.rows);
    } else {
        local_147 = true;
    }
    bool _e90 = local_147;
    if (_e90) {
        const LabelOut _e91 = label_quad_hidden();
        const LabelOut labelout_2 = _e91;
        return labelout_2;
    }
    float2 content = float2(a_width_px, cell_h);
    float edge_1 = (texel_exact ? lp.gutter : LABEL_EDGE_PX);
    float2 local_223 = (corner_5 * (content + ((2.0 * edge_1)).xx));
    float2 offset_px_1 = ((frame.right * local_223.x) + (frame.up * local_223.y));
    out_36.pos = float4((frame.centre + (offset_px_1 * t_7.pixel_to_ndc)), 0.0, 1.0);
    float2 f_2 = ((local_223 / content) + float2(0.5, 0.5));
    float2 cell_origin = float2((float(column) * lp.cell_stride_w), (float(row_46) * lp.cell_stride_h));
    float2 content_origin = (cell_origin + (lp.gutter).xx);
    float2 sample_lo = (content_origin + (0.5).xx);
    float2 cell_sample_hi = ((cell_origin + float2(lp.cell_stride_w, lp.cell_stride_h)) - ((lp.gutter + 0.5)).xx);
    float2 content_sample_hi = (content_origin + max((float2(a_width_px, cell_h) - (0.5).xx), (0.5).xx));
    float2 sample_hi = min(content_sample_hi, cell_sample_hi);
    float2 cell_edge_lo = (cell_origin + (0.5).xx);
    if (texel_exact) {
        out_36.uv = ((content_origin + (content * float2(f_2.x, (1.0 - f_2.y)))) / float2(lp.atlas_w, lp.atlas_h));
        LabelOut _e168 = out_36;
        const LabelOut labelout_3 = _e168;
        return labelout_3;
    }
    float2 sample_px = clamp(lerp(sample_lo, sample_hi, float2(f_2.x, (1.0 - f_2.y))), cell_edge_lo, (cell_sample_hi + (lp.gutter).xx));
    out_36.uv = (sample_px / float2(lp.atlas_w, lp.atlas_h));
    LabelOut _e184 = out_36;
    const LabelOut labelout_4 = _e184;
    return labelout_4;
}

float4 value_label_cell(uint member_2, uint row_33)
{
    uint _e6 = value_label.shape.y;
    float4 _e10 = asfloat(value_label_cells.Load4(((member_2 * _e6) + row_33)*16));
    return _e10;
}

float value_label_height()
{
    float _e3 = value_label.atlas.cell_stride_h;
    float _e7 = value_label.atlas.gutter;
    return (_e3 - (2.0 * _e7));
}

ValueLabelBox ConstructValueLabelBox(bool arg0, float4 arg1) {
    ValueLabelBox ret = (ValueLabelBox)0;
    ret.valid = arg0;
    ret.rect = arg1;
    return ret;
}

ValueLabelBox value_label_hidden()
{
    const ValueLabelBox valuelabelbox = ConstructValueLabelBox(false, (0.0).xxxx);
    return valuelabelbox;
}

ValueLabelBox value_label_box_at(uint row_34, float2 centre_1, float2 size)
{
    bool local_148 = (bool)0;

    uint _e6 = value_label.shape.z;
    const float4 _e7 = value_label_cell(_e6, row_34);
    float2 origin = floor((((centre_1 + _e7.zw) - (size * 0.5)) + (0.5).xx));
    const bool _e18 = bar_finite(origin.x);
    if (!(!(_e18))) {
        const bool _e24 = bar_finite(origin.y);
        local_148 = !(_e24);
    } else {
        local_148 = true;
    }
    bool _e27 = local_148;
    if (_e27) {
        const ValueLabelBox _e28 = value_label_hidden();
        const ValueLabelBox valuelabelbox_1 = _e28;
        return valuelabelbox_1;
    }
    const ValueLabelBox valuelabelbox_2 = ConstructValueLabelBox(true, float4(origin, (origin + size)));
    return valuelabelbox_2;
}

float value_label_centre_y(float baseline, float2 size_1)
{
    float _e5 = value_label.metrics.y;
    return ((baseline + _e5) - (size_1.y * 0.5));
}

float4 value_label_data_area()
{
    float2 _e4 = transform.pixel_to_ndc;
    float2 chart = ((2.0).xx / _e4);
    float2 lo_10 = transform.data_to_panel_offset;
    float2 _e11 = transform.data_to_panel_offset;
    float2 _e14 = transform.data_to_panel_scale;
    float2 hi_10 = (_e11 + _e14);
    return float4((lo_10.x * chart.x), (chart.y - (hi_10.y * chart.y)), (hi_10.x * chart.x), (chart.y - (lo_10.y * chart.y)));
}

bool value_label_crosses(float2 centre_2, float2 size_2, float2 dir)
{
    bool local_149 = (bool)0;
    bool local_150 = (bool)0;
    bool local_151 = (bool)0;
    bool local_152 = (bool)0;
    bool local_153 = (bool)0;
    bool local_154 = (bool)0;
    bool local_155 = (bool)0;

    const float4 _e3 = value_label_data_area();
    float2 lo_11 = (centre_2 - (size_2 * 0.5));
    float2 hi_11 = (centre_2 + (size_2 * 0.5));
    if ((dir.x > VALUE_LABEL_FLIP_EPSILON)) {
        local_149 = (hi_11.x > _e3.z);
    } else {
        local_149 = false;
    }
    bool _e19 = local_149;
    if (!(_e19)) {
        if ((dir.x < -0.001)) {
            local_151 = (lo_11.x < _e3.x);
        } else {
            local_151 = false;
        }
        bool _e32 = local_151;
        local_150 = _e32;
    } else {
        local_150 = true;
    }
    bool _e34 = local_150;
    if (!(_e34)) {
        if ((dir.y > VALUE_LABEL_FLIP_EPSILON)) {
            local_153 = (hi_11.y > _e3.w);
        } else {
            local_153 = false;
        }
        bool _e47 = local_153;
        local_152 = _e47;
    } else {
        local_152 = true;
    }
    bool _e49 = local_152;
    if (!(_e49)) {
        if ((dir.y < -0.001)) {
            local_155 = (lo_11.y < _e3.y);
        } else {
            local_155 = false;
        }
        bool _e62 = local_155;
        local_154 = _e62;
    } else {
        local_154 = true;
    }
    bool _e64 = local_154;
    return _e64;
}

ValueLabelBox value_label_wedge(uint row_35, CategoryBar bar_13, bool grouped, float2 size_3, uint placement)
{
    bool inside_3 = (bool)0;
    bool local_156 = (bool)0;
    bool local_157 = (bool)0;
    float2 box_centre = (float2)0;

    float2 centre_13 = bar_13.wedge.xy;
    float r_outer_2 = bar_13.wedge.z;
    float r_inner_2 = (r_outer_2 * bar_13.wedge.w);
    float mid_3 = (bar_13.arc.x + (bar_13.arc.y * 0.5));
    float2 dir_3 = float2(cos(mid_3), sin(mid_3));
    float gap_6 = value_label.metrics.x;
    float font_1 = value_label.metrics.z;
    float reach_3 = (((abs(dir_3.x) * size_3.x) * 0.5) + ((abs(dir_3.y) * size_3.y) * 0.5));
    inside_3 = (placement == VALUE_LABEL_INSIDE);
    if ((placement == VALUE_LABEL_AUTO)) {
        inside_3 = !(grouped);
        float _e53 = value_label.metrics.w;
        float pad_1 = (VALUE_LABEL_FIT_PAD * _e53);
        float depth_2 = (r_outer_2 - r_inner_2);
        float width_4 = (((r_outer_2 + r_inner_2) * 0.5) * bar_13.arc.y);
        bool _e62 = inside_3;
        if (_e62) {
            if (!(((size_3.x + pad_1) > max(width_4, depth_2)))) {
                local_157 = ((font_1 * VALUE_LABEL_FIT_HEIGHT) > min(width_4, depth_2));
            } else {
                local_157 = true;
            }
            bool _e77 = local_157;
            local_156 = _e77;
        } else {
            local_156 = false;
        }
        bool _e79 = local_156;
        if (_e79) {
            const ValueLabelBox _e80 = value_label_hidden();
            const ValueLabelBox valuelabelbox_3 = _e80;
            return valuelabelbox_3;
        }
    }
    bool _e81 = inside_3;
    if (_e81) {
        const ValueLabelBox _e87 = value_label_box_at(row_35, (centre_13 + ((dir_3 * (r_outer_2 + r_inner_2)) * 0.5)), size_3);
        const ValueLabelBox valuelabelbox_4 = _e87;
        return valuelabelbox_4;
    }
    if (!(bar_13.exposed)) {
        const ValueLabelBox _e90 = value_label_hidden();
        const ValueLabelBox valuelabelbox_5 = _e90;
        return valuelabelbox_5;
    }
    bool outward_1 = (bar_13.end_px >= (r_outer_2 - 0.001));
    float2 anchor = (centre_13 + (dir_3 * (outward_1 ? r_outer_2 : r_inner_2)));
    float2 away = (outward_1 ? dir_3 : -(dir_3));
    box_centre = (anchor + (away * (gap_6 + reach_3)));
    float2 _e104 = box_centre;
    const bool _e105 = value_label_crosses(_e104, size_3, away);
    if (_e105) {
        box_centre = (anchor - (away * (gap_6 + reach_3)));
    }
    float2 _e109 = box_centre;
    const ValueLabelBox _e110 = value_label_box_at(row_35, _e109, size_3);
    const ValueLabelBox valuelabelbox_6 = _e110;
    return valuelabelbox_6;
}

float value_label_beside(float x_2, float gap, float width_1, float side_1)
{
    return ((side_1 > 0.0) ? ((x_2 + gap) + (width_1 * 0.5)) : ((x_2 - gap) - (width_1 * 0.5)));
}

float value_label_across(float y_2, float gap_1, float font, float2 size_4, float side_2)
{
    const float _e11 = value_label_centre_y(((side_2 < 0.0) ? (y_2 - gap_1) : ((y_2 + gap_1) + font)), size_4);
    return _e11;
}

ValueLabelBox value_label_bar_at(uint row_36, CategoryBar bar_14, bool grouped_1, float2 size_5, uint placement_1)
{
    bool inside_4 = (bool)0;
    bool local_158 = (bool)0;
    bool local_159 = (bool)0;
    float2 centre_3 = (float2)0;
    float2 dir_1 = (float2)0;

    if (!(bar_14.valid)) {
        const ValueLabelBox _e7 = value_label_hidden();
        const ValueLabelBox valuelabelbox_7 = _e7;
        return valuelabelbox_7;
    }
    if ((bar_14.wedge.z > 0.0)) {
        const ValueLabelBox _e12 = value_label_wedge(row_36, bar_14, grouped_1, size_5, placement_1);
        const ValueLabelBox valuelabelbox_8 = _e12;
        return valuelabelbox_8;
    }
    uint _e15 = category_params.horizontal;
    bool horizontal_20 = (_e15 != 0u);
    float gap_7 = value_label.metrics.x;
    float font_2 = value_label.metrics.z;
    float2 middle_1 = ((bar_14.rect.xy + bar_14.rect.zw) * 0.5);
    inside_4 = (placement_1 == VALUE_LABEL_INSIDE);
    float _e40 = value_label.metrics.w;
    float pad_2 = (VALUE_LABEL_FIT_PAD * _e40);
    if (((size_5.x + pad_2) <= (bar_14.rect.z - bar_14.rect.x))) {
        local_158 = ((font_2 * VALUE_LABEL_FIT_HEIGHT) <= (bar_14.rect.w - bar_14.rect.y));
    } else {
        local_158 = false;
    }
    bool fits = local_158;
    if ((placement_1 == VALUE_LABEL_AUTO)) {
        inside_4 = !(grouped_1);
        bool _e65 = inside_4;
        if (_e65) {
            local_159 = !(fits);
        } else {
            local_159 = false;
        }
        bool _e70 = local_159;
        if (_e70) {
            const ValueLabelBox _e71 = value_label_hidden();
            const ValueLabelBox valuelabelbox_9 = _e71;
            return valuelabelbox_9;
        }
    }
    if ((placement_1 == VALUE_LABEL_INSIDE_OR_BESIDE)) {
        inside_4 = fits;
    }
    bool _e74 = inside_4;
    if (_e74) {
        const float _e80 = value_label_centre_y((middle_1.y + (font_2 * VALUE_LABEL_CENTRE_BASELINE)), size_5);
        float2 centre_14 = float2(middle_1.x, _e80);
        const ValueLabelBox _e82 = value_label_box_at(row_36, centre_14, size_5);
        const ValueLabelBox valuelabelbox_10 = _e82;
        return valuelabelbox_10;
    }
    if (!(bar_14.exposed)) {
        const ValueLabelBox _e85 = value_label_hidden();
        const ValueLabelBox valuelabelbox_11 = _e85;
        return valuelabelbox_11;
    }
    float end_5 = bar_14.end_px;
    if (horizontal_20) {
        bool right = (end_5 >= middle_1.x);
        dir_1 = float2((right ? 1.0 : -1.0), 0.0);
        float _e98 = dir_1.x;
        const float _e99 = value_label_beside(end_5, gap_7, size_5.x, _e98);
        const float _e104 = value_label_centre_y((middle_1.y + (font_2 * VALUE_LABEL_CENTRE_BASELINE)), size_5);
        centre_3 = float2(_e99, _e104);
        float2 _e106 = centre_3;
        float2 _e107 = dir_1;
        const bool _e108 = value_label_crosses(_e106, size_5, _e107);
        if (_e108) {
            float _e112 = dir_1.x;
            const float _e114 = value_label_beside(end_5, gap_7, size_5.x, -(_e112));
            centre_3.x = _e114;
        }
    } else {
        dir_1 = float2(0.0, ((end_5 <= middle_1.y) ? -1.0 : 1.0));
        float _e124 = dir_1.y;
        const float _e125 = value_label_across(end_5, gap_7, font_2, size_5, _e124);
        centre_3 = float2(middle_1.x, _e125);
        float2 _e127 = centre_3;
        float2 _e128 = dir_1;
        const bool _e129 = value_label_crosses(_e127, size_5, _e128);
        if (_e129) {
            float _e132 = dir_1.y;
            const float _e134 = value_label_across(end_5, gap_7, font_2, size_5, -(_e132));
            centre_3.y = _e134;
        }
    }
    float2 _e135 = centre_3;
    const ValueLabelBox _e136 = value_label_box_at(row_36, _e135, size_5);
    const ValueLabelBox valuelabelbox_12 = _e136;
    return valuelabelbox_12;
}

ValueLabelBox value_label_bar(uint row_37, float2 size_6, uint placement_2)
{
    const ResolvedBarStyle _e3 = category_geometry_style();
    const ResolvedBarStyle _e4 = resolve_bar_style(_e3, row_37);
    const CategoryBar _e5 = category_bar(row_37, _e4);
    uint _e8 = category_params.mode;
    const ValueLabelBox _e11 = value_label_bar_at(row_37, _e5, (_e8 == CATEGORY_BAR_MODE_GROUPED), size_6, placement_2);
    const ValueLabelBox valuelabelbox_13 = _e11;
    return valuelabelbox_13;
}

ValueLabelBox value_label_range_bar(uint row_38, float2 size_7, uint placement_3)
{
    const ResolvedBarStyle _e3 = category_geometry_style();
    const RangeBar _e4 = range_bar(row_38, _e3);
    CategoryBar bar_18 = ConstructCategoryBar(_e4.valid, _e4.rect, _e4.radii, 0u, _e4.end_px, true, (0.0).xxxx, (0.0).xxxx);
    const ValueLabelBox _e17 = value_label_bar_at(row_38, bar_18, true, size_7, placement_3);
    const ValueLabelBox valuelabelbox_14 = _e17;
    return valuelabelbox_14;
}

float2 value_label_beside_box(BoxLayout slot_3, float median, float side_3, float2 size_8, bool horizontal_7)
{
    float gap_8 = value_label.metrics.x;
    float font_3 = value_label.metrics.z;
    float edge_2 = ((side_3 > 0.0) ? slot_3.cross1_ : slot_3.cross0_);
    if (horizontal_7) {
        const float _e18 = value_label_across(edge_2, gap_8, font_3, size_8, side_3);
        return float2(median, _e18);
    }
    const float _e21 = value_label_beside(edge_2, gap_8, size_8.x, side_3);
    const float _e25 = value_label_centre_y((median + (font_3 * VALUE_LABEL_CENTRE_BASELINE)), size_8);
    return float2(_e21, _e25);
}

float value_label_farther(float a_13, float b_16, bool horizontal_8)
{
    const bool _e3 = bar_finite(b_16);
    if (!(_e3)) {
        return a_13;
    }
    return (horizontal_8 ? max(a_13, b_16) : min(a_13, b_16));
}

ValueLabelBox value_label_box_plot(uint row_39, float2 size_9)
{
    bool local_160 = (bool)0;
    bool local_161 = (bool)0;
    float side_4 = (float)0;
    float2 centre_4 = (float2)0;
    BoxLayout place_7 = (BoxLayout)0;
    float top = 0.0;
    bool has_top = false;
    uint h_11 = 0u;
    bool local_162 = (bool)0;
    bool local_163 = (bool)0;
    uint k_22 = (uint)0;
    bool local_164 = (bool)0;
    bool local_165 = (bool)0;
    bool local_166 = (bool)0;
    float2 centre_5 = (float2)0;

    const BoxStats _e2 = box_stats(row_39);
    const ResolvedBarStyle _e3 = category_geometry_style();
    const ResolvedBarStyle _e4 = box_body_style(_e3, row_39);
    uint _e7 = category_params.horizontal;
    bool horizontal_21 = (_e7 != 0u);
    const BoxLayout _e12 = box_slot(_e2.position, _e2.q_low, _e4);
    const BoxLayout _e13 = box_narrowed(_e12);
    if (_e2.valid) {
        local_160 = _e13.valid;
    } else {
        local_160 = false;
    }
    bool _e19 = local_160;
    if (_e19) {
        const float _e22 = box_along(_e2.position, _e2.median);
        if (!(!(_e12.valid))) {
            const bool _e28 = bar_finite(_e22);
            local_161 = !(_e28);
        } else {
            local_161 = true;
        }
        bool _e31 = local_161;
        if (_e31) {
            const ValueLabelBox _e32 = value_label_hidden();
            const ValueLabelBox valuelabelbox_15 = _e32;
            return valuelabelbox_15;
        }
        side_4 = (horizontal_21 ? -1.0 : 1.0);
        if ((abs(_e12.offset) > 0.5)) {
            side_4 = sign(_e12.offset);
        }
        float _e43 = side_4;
        const float2 _e44 = value_label_beside_box(_e12, _e22, _e43, size_9, horizontal_21);
        centre_4 = _e44;
        float _e46 = side_4;
        float _e49 = side_4;
        float2 dir_4 = (horizontal_21 ? float2(0.0, _e49) : float2(_e46, 0.0));
        float2 _e53 = centre_4;
        const bool _e54 = value_label_crosses(_e53, size_9, dir_4);
        if (_e54) {
            float _e55 = side_4;
            const float2 _e57 = value_label_beside_box(_e12, _e22, -(_e55), size_9, horizontal_21);
            centre_4 = _e57;
        }
        float2 _e58 = centre_4;
        const ValueLabelBox _e59 = value_label_box_at(row_39, _e58, size_9);
        const ValueLabelBox valuelabelbox_16 = _e59;
        return valuelabelbox_16;
    }
    uint _e62 = category_params.positions;
    const float2 _e63 = category_pair(_e62, row_39);
    place_7 = _e13;
    place_7.valid = false;
    uint2 loop_bound_26 = uint2(4294967295u, 4294967295u);
    bool loop_init_24 = true;
    while(true) {
        if (all(loop_bound_26 == uint2(0u, 0u))) { break; }
        loop_bound_26 -= uint2(loop_bound_26.y == 0u, 1u);
        if (!loop_init_24) {
            uint _e147 = h_11;
            h_11 = (_e147 + 1u);
        }
        loop_init_24 = false;
        uint _e73 = h_11;
        if ((_e73 < 2u)) {
        } else {
            break;
        }
        {
            uint _e78 = h_11;
            const uint _e81 = box_lane((BOX_LANE_VIOLIN_CURVES + (2u * _e78)));
            uint _e84 = h_11;
            const uint _e89 = box_lane(((BOX_LANE_VIOLIN_CURVES + (2u * _e84)) + 1u));
            if (!((_e81 == BOX_LANE_ABSENT))) {
                local_162 = (_e89 == BOX_LANE_ABSENT);
            } else {
                local_162 = true;
            }
            bool _e98 = local_162;
            if (!(_e98)) {
                const bool _e102 = category_finite(_e63);
                local_163 = !(_e102);
            } else {
                local_163 = true;
            }
            bool _e105 = local_163;
            if (_e105) {
                continue;
            }
            const uint _e106 = box_ragged_offset(_e89, row_39);
            const uint _e109 = box_ragged_offset(_e89, (row_39 + 1u));
            if ((_e109 <= _e106)) {
                continue;
            }
            k_22 = 0u;
            uint2 loop_bound_27 = uint2(4294967295u, 4294967295u);
            bool loop_init_25 = true;
            while(true) {
                if (all(loop_bound_27 == uint2(0u, 0u))) { break; }
                loop_bound_27 -= uint2(loop_bound_27.y == 0u, 1u);
                if (!loop_init_25) {
                    uint _e144 = k_22;
                    k_22 = (_e144 + 1u);
                }
                loop_init_25 = false;
                uint _e113 = k_22;
                if ((_e113 < 2u)) {
                } else {
                    break;
                }
                {
                    uint _e118 = k_22;
                    const float2 _e122 = category_pair(_e81, ((_e118 == 1u) ? (_e109 - 1u) : _e106));
                    const bool _e123 = category_finite(_e122);
                    if (!(_e123)) {
                        continue;
                    }
                    const float _e125 = box_along(_e63, _e122);
                    float _e126 = top;
                    const float _e127 = value_label_farther(_e126, _e125, horizontal_21);
                    bool _e128 = has_top;
                    if (!(!(_e128))) {
                        float _e133 = top;
                        const bool _e134 = bar_finite(_e133);
                        local_164 = !(_e134);
                    } else {
                        local_164 = true;
                    }
                    bool _e137 = local_164;
                    top = (_e137 ? _e125 : _e127);
                    has_top = true;
                    bool _e141 = place_7.valid;
                    if (!(_e141)) {
                        const BoxLayout _e143 = box_slot(_e63, _e122, _e4);
                        place_7 = _e143;
                    }
                }
            }
        }
    }
    bool _e151 = place_7.valid;
    if (!(!(_e151))) {
        bool _e156 = has_top;
        local_165 = !(_e156);
    } else {
        local_165 = true;
    }
    bool _e159 = local_165;
    if (!(_e159)) {
        float _e163 = top;
        const bool _e164 = bar_finite(_e163);
        local_166 = !(_e164);
    } else {
        local_166 = true;
    }
    bool _e167 = local_166;
    if (_e167) {
        const ValueLabelBox _e168 = value_label_hidden();
        const ValueLabelBox valuelabelbox_17 = _e168;
        return valuelabelbox_17;
    }
    float gap_9 = value_label.metrics.x;
    float font_4 = value_label.metrics.z;
    if (horizontal_21) {
        float _e178 = top;
        const float _e181 = value_label_beside(_e178, gap_9, size_9.x, 1.0);
        float _e183 = place_7.middle;
        const float _e187 = value_label_centre_y((_e183 + (font_4 * VALUE_LABEL_CENTRE_BASELINE)), size_9);
        centre_5 = float2(_e181, _e187);
        float2 _e189 = centre_5;
        const bool _e193 = value_label_crosses(_e189, size_9, float2(1.0, 0.0));
        if (_e193) {
            float _e195 = top;
            const float _e198 = value_label_beside(_e195, gap_9, size_9.x, -1.0);
            centre_5.x = _e198;
        }
    } else {
        float _e200 = place_7.middle;
        float _e201 = top;
        const float _e203 = value_label_across(_e201, gap_9, font_4, size_9, -1.0);
        centre_5 = float2(_e200, _e203);
        float2 _e205 = centre_5;
        const bool _e209 = value_label_crosses(_e205, size_9, float2(0.0, -1.0));
        if (_e209) {
            float _e211 = top;
            const float _e213 = value_label_across(_e211, gap_9, font_4, size_9, 1.0);
            centre_5.y = _e213;
        }
    }
    float2 _e214 = centre_5;
    const ValueLabelBox _e215 = value_label_box_at(row_39, _e214, size_9);
    const ValueLabelBox valuelabelbox_18 = _e215;
    return valuelabelbox_18;
}

float4 value_label_no_rect()
{
    return float4(1e30, 1e30, -1e30, -1e30);
}

RadarSpokeLabel ConstructRadarSpokeLabel(bool arg0, uint arg1, float arg2, float2 arg3, float2 arg4, float arg5) {
    RadarSpokeLabel ret = (RadarSpokeLabel)0;
    ret.valid = arg0;
    ret.member = arg1;
    ret.t = arg2;
    ret.vertex = arg3;
    ret.size = arg4;
    ret.clear = arg5;
    return ret;
}

RadarSpokeLabel value_label_radar_none()
{
    const RadarSpokeLabel radarspokelabel = ConstructRadarSpokeLabel(false, 0u, 0.0, (0.0).xx, (0.0).xx, 0.0);
    return radarspokelabel;
}

RadarSpokeLabel value_label_radar_member(uint k_23, uint row_40, float2 x_3, RadarSpoke spoke)
{
    bool local_167 = (bool)0;
    bool local_168 = (bool)0;
    bool local_169 = (bool)0;

    const float4 _e4 = value_label_cell(k_23, row_40);
    const float _e6 = value_label_height();
    float2 size_17 = float2(_e4.x, _e6);
    if (!(!((size_17.x > 0.0)))) {
        local_167 = !((size_17.y > 0.0));
    } else {
        local_167 = true;
    }
    bool _e20 = local_167;
    if (_e20) {
        const RadarSpokeLabel _e21 = value_label_radar_none();
        const RadarSpokeLabel radarspokelabel_1 = _e21;
        return radarspokelabel_1;
    }
    const float2 _e22 = category_value(k_23, row_40);
    const bool _e23 = category_finite(_e22);
    if (!(_e23)) {
        const RadarSpokeLabel _e25 = value_label_radar_none();
        const RadarSpokeLabel radarspokelabel_2 = _e25;
        return radarspokelabel_2;
    }
    Transform _e27 = transform;
    const float2 _e28 = data_to_ndc(_e27, x_3, _e22);
    const float2 _e29 = category_px(_e28);
    float t_12 = dot((_e29 - spoke.inner), spoke.u);
    const bool _e35 = bar_finite(_e29.x);
    if (!(!(_e35))) {
        const bool _e41 = bar_finite(_e29.y);
        local_168 = !(_e41);
    } else {
        local_168 = true;
    }
    bool _e44 = local_168;
    if (!(_e44)) {
        const bool _e48 = bar_finite(t_12);
        local_169 = !(_e48);
    } else {
        local_169 = true;
    }
    bool _e51 = local_169;
    if (_e51) {
        const RadarSpokeLabel _e52 = value_label_radar_none();
        const RadarSpokeLabel radarspokelabel_3 = _e52;
        return radarspokelabel_3;
    }
    float _e60 = value_label.metrics.x;
    const RadarSpokeLabel radarspokelabel_4 = ConstructRadarSpokeLabel(true, k_23, t_12, _e29, size_17, (max(_e4.y, 0.0) + _e60));
    return radarspokelabel_4;
}

bool value_label_radar_before(RadarSpokeLabel a_14, RadarSpokeLabel b_17)
{
    bool local_170 = (bool)0;
    bool local_171 = (bool)0;

    if (!((a_14.t > b_17.t))) {
        if ((a_14.t == b_17.t)) {
            local_171 = (a_14.member < b_17.member);
        } else {
            local_171 = false;
        }
        bool _e17 = local_171;
        local_170 = _e17;
    } else {
        local_170 = true;
    }
    bool _e19 = local_170;
    return _e19;
}

RadarSpokeLabel value_label_radar_next(RadarSpokeLabel after, uint row_41, float2 x_4, RadarSpoke spoke_1)
{
    RadarSpokeLabel best_14 = (RadarSpokeLabel)0;
    uint k_24 = 0u;
    bool local_172 = (bool)0;
    bool local_173 = (bool)0;
    bool local_174 = (bool)0;

    const RadarSpokeLabel _e4 = value_label_radar_none();
    best_14 = _e4;
    uint2 loop_bound_28 = uint2(4294967295u, 4294967295u);
    bool loop_init_26 = true;
    while(true) {
        if (all(loop_bound_28 == uint2(0u, 0u))) { break; }
        loop_bound_28 -= uint2(loop_bound_28.y == 0u, 1u);
        if (!loop_init_26) {
            uint _e40 = k_24;
            k_24 = (_e40 + 1u);
        }
        loop_init_26 = false;
        uint _e8 = k_24;
        uint _e12 = value_label.shape.w;
        if ((_e8 < _e12)) {
        } else {
            break;
        }
        {
            uint _e14 = k_24;
            const RadarSpokeLabel _e15 = value_label_radar_member(_e14, row_41, x_4, spoke_1);
            if (!(!(_e15.valid))) {
                if (after.valid) {
                    const bool _e24 = value_label_radar_before(after, _e15);
                    local_173 = !(_e24);
                } else {
                    local_173 = false;
                }
                bool _e27 = local_173;
                local_172 = _e27;
            } else {
                local_172 = true;
            }
            bool _e29 = local_172;
            if (_e29) {
                continue;
            }
            bool _e31 = best_14.valid;
            if (!(!(_e31))) {
                RadarSpokeLabel _e36 = best_14;
                const bool _e37 = value_label_radar_before(_e15, _e36);
                local_174 = _e37;
            } else {
                local_174 = true;
            }
            bool _e39 = local_174;
            if (_e39) {
                best_14 = _e15;
            }
        }
    }
    RadarSpokeLabel _e43 = best_14;
    const RadarSpokeLabel radarspokelabel_5 = _e43;
    return radarspokelabel_5;
}

float value_label_half_across(float2 n_5, float2 size_10)
{
    return (((abs(n_5.x) * size_10.x) * 0.5) + ((abs(n_5.y) * size_10.y) * 0.5));
}

float2 value_label_polar_centre()
{
    float2 _e2 = transform.data_to_panel_offset;
    float2 _e5 = transform.data_to_panel_scale;
    const float2 _e14 = category_px((((_e2 + (_e5 * 0.5)) * 2.0) - (1.0).xx));
    return _e14;
}

float2 value_label_inside_rim(float2 centre_6, float2 size_11, float2 u_2)
{
    float travel = 0.0;
    uint k_25 = 0u;

    float rim = transform.polar_extent.w;
    const float2 _e7 = value_label_polar_centre();
    uint2 loop_bound_29 = uint2(4294967295u, 4294967295u);
    bool loop_init_27 = true;
    while(true) {
        if (all(loop_bound_29 == uint2(0u, 0u))) { break; }
        loop_bound_29 -= uint2(loop_bound_29.y == 0u, 1u);
        if (!loop_init_27) {
            uint _e47 = k_25;
            k_25 = (_e47 + 1u);
        }
        loop_init_27 = false;
        uint _e12 = k_25;
        if ((_e12 < 4u)) {
        } else {
            break;
        }
        {
            uint _e15 = k_25;
            uint _e23 = k_25;
            float2 corner_6 = float2((((_e15 & 1u) == 1u) ? 0.5 : -0.5), ((_e23 >= 2u) ? 0.5 : -0.5));
            float2 p_42 = ((centre_6 + (corner_6 * size_11)) - _e7);
            float along_10 = dot(p_42, u_2);
            float across_4 = max((dot(p_42, p_42) - (along_10 * along_10)), 0.0);
            float _e39 = travel;
            travel = max(_e39, (along_10 - sqrt(max(((rim * rim) - across_4), 0.0))));
        }
    }
    float _e50 = travel;
    return (centre_6 - (u_2 * _e50));
}

float2 value_label_radar_side(RadarSpokeLabel l, float side_5, RadarSpoke spoke_2)
{
    float2 n_9 = (spoke_2.n * side_5);
    const float _e8 = value_label_half_across(n_9, l.size);
    float2 centre_15 = (l.vertex + (n_9 * (l.clear + _e8)));
    const float2 _e14 = value_label_inside_rim(centre_15, l.size, spoke_2.u);
    return _e14;
}

float4 value_label_rect(float2 centre_7, float2 size_12)
{
    return float4((centre_7 - (size_12 * 0.5)), (centre_7 + (size_12 * 0.5)));
}

bool value_label_touch(float4 a_15, float4 b_18)
{
    bool local_175 = (bool)0;
    bool local_176 = (bool)0;
    bool local_177 = (bool)0;

    float g_4 = value_label.radar.x;
    if ((a_15.x < (b_18.z + g_4))) {
        local_175 = (b_18.x < (a_15.z + g_4));
    } else {
        local_175 = false;
    }
    bool _e17 = local_175;
    if (_e17) {
        local_176 = (a_15.y < (b_18.w + g_4));
    } else {
        local_176 = false;
    }
    bool _e25 = local_176;
    if (_e25) {
        local_177 = (b_18.y < (a_15.w + g_4));
    } else {
        local_177 = false;
    }
    bool _e33 = local_177;
    return _e33;
}

bool value_label_meets_ring_labels(float2 centre_8, float2 size_13)
{
    bool local_178 = (bool)0;
    bool local_179 = (bool)0;
    bool local_180 = (bool)0;
    bool local_181 = (bool)0;
    float2 lo_5 = (1e30).xx;
    float2 hi_5 = (-1e30).xx;
    uint k_26 = 0u;
    bool local_182 = (bool)0;

    float4 band_2 = value_label.ring;
    if (!(!((band_2.x <= band_2.y)))) {
        local_178 = !((band_2.z <= band_2.w));
    } else {
        local_178 = true;
    }
    bool _e17 = local_178;
    if (_e17) {
        return false;
    }
    float rim_1 = transform.polar_extent.w;
    float pad_3 = value_label.radar.x;
    float4 _e29 = value_label.radar;
    float2 ray = _e29.zw;
    float2 across_5 = float2(ray.y, -(ray.x));
    const float2 _e35 = value_label_polar_centre();
    float a0_1 = ((band_2.x * rim_1) - pad_3);
    float a1_1 = ((band_2.y * rim_1) + pad_3);
    float b0_ = ((band_2.z * rim_1) - pad_3);
    float b1_ = ((band_2.w * rim_1) + pad_3);
    float2 rel = (centre_8 - _e35);
    const float _e49 = value_label_half_across(ray, size_13);
    const float _e50 = value_label_half_across(across_5, size_13);
    float along_at = dot(rel, ray);
    float across_at = dot(rel, across_5);
    if (!(((along_at + _e49) <= a0_1))) {
        local_179 = ((along_at - _e49) >= a1_1);
    } else {
        local_179 = true;
    }
    bool _e61 = local_179;
    if (!(_e61)) {
        local_180 = ((across_at + _e50) <= b0_);
    } else {
        local_180 = true;
    }
    bool _e68 = local_180;
    if (!(_e68)) {
        local_181 = ((across_at - _e50) >= b1_);
    } else {
        local_181 = true;
    }
    bool _e75 = local_181;
    if (_e75) {
        return false;
    }
    uint2 loop_bound_30 = uint2(4294967295u, 4294967295u);
    bool loop_init_28 = true;
    while(true) {
        if (all(loop_bound_30 == uint2(0u, 0u))) { break; }
        loop_bound_30 -= uint2(loop_bound_30.y == 0u, 1u);
        if (!loop_init_28) {
            uint _e106 = k_26;
            k_26 = (_e106 + 1u);
        }
        loop_init_28 = false;
        uint _e85 = k_26;
        if ((_e85 < 4u)) {
        } else {
            break;
        }
        {
            uint _e88 = k_26;
            uint _e96 = k_26;
            float2 p_43 = ((_e35 + (ray * (((_e88 & 1u) == 1u) ? a1_1 : a0_1))) + (across_5 * ((_e96 >= 2u) ? b1_ : b0_)));
            float2 _e102 = lo_5;
            lo_5 = min(_e102, p_43);
            float2 _e104 = hi_5;
            hi_5 = max(_e104, p_43);
        }
    }
    float2 box_lo = (centre_8 - (size_13 * 0.5));
    float2 box_hi = (centre_8 + (size_13 * 0.5));
    float2 _e115 = hi_5;
    if (all((box_lo < _e115))) {
        float2 _e120 = lo_5;
        local_182 = all((box_hi > _e120));
    } else {
        local_182 = false;
    }
    bool _e124 = local_182;
    return _e124;
}

bool value_label_radar_blocked(float2 centre_9, float2 size_14, float4 prev1_, float4 prev2_)
{
    bool local_183 = (bool)0;
    bool local_184 = (bool)0;

    const float4 _e4 = value_label_rect(centre_9, size_14);
    const bool _e5 = value_label_touch(_e4, prev1_);
    if (!(_e5)) {
        const bool _e9 = value_label_touch(_e4, prev2_);
        local_183 = _e9;
    } else {
        local_183 = true;
    }
    bool _e11 = local_183;
    if (!(_e11)) {
        const bool _e15 = value_label_meets_ring_labels(centre_9, size_14);
        local_184 = _e15;
    } else {
        local_184 = true;
    }
    bool _e17 = local_184;
    return _e17;
}

float2 value_label_radar_along(RadarSpokeLabel l_1, float2 d_6)
{
    const float _e5 = value_label_half_across(d_6, l_1.size);
    return (l_1.vertex + (d_6 * (l_1.clear + _e5)));
}

bool value_label_past_rim(float2 centre_10, float2 size_15)
{
    float rim_2 = transform.polar_extent.w;
    const float2 _e6 = value_label_polar_centre();
    float2 lo_12 = ((centre_10 - (size_15 * 0.5)) - _e6);
    float2 hi_12 = ((centre_10 + (size_15 * 0.5)) - _e6);
    float2 far = max(abs(lo_12), abs(hi_12));
    return (dot(far, far) > (rim_2 * rim_2));
}

bool value_label_radar_flips(RadarSpokeLabel l_2, RadarSpoke spoke_3)
{
    bool local_185 = (bool)0;

    const float2 _e3 = value_label_radar_along(l_2, spoke_3.u);
    const bool _e6 = value_label_crosses(_e3, l_2.size, spoke_3.u);
    if (!(_e6)) {
        const bool _e11 = value_label_past_rim(_e3, l_2.size);
        local_185 = _e11;
    } else {
        local_185 = true;
    }
    bool _e13 = local_185;
    return _e13;
}

bool value_label_radar_splits(RadarSpokeLabel cur, float2 home, RadarSpokeLabel following, RadarSpoke spoke_4)
{
    bool local_186 = (bool)0;

    const float4 _e5 = value_label_rect(home, cur.size);
    const bool _e6 = value_label_radar_flips(following, spoke_4);
    const float2 _e11 = value_label_radar_along(following, (_e6 ? -(spoke_4.u) : spoke_4.u));
    const float4 _e13 = value_label_rect(_e11, following.size);
    const bool _e14 = value_label_touch(_e5, _e13);
    if (!(_e14)) {
        return false;
    }
    float _e24 = value_label.radar.x;
    if (!((abs((cur.t - following.t)) <= _e24))) {
        local_186 = _e6;
    } else {
        local_186 = true;
    }
    bool _e30 = local_186;
    if (_e30) {
        return true;
    }
    const float2 _e34 = value_label_radar_along(following, -(spoke_4.u));
    const float4 _e36 = value_label_rect(_e34, following.size);
    const bool _e37 = value_label_touch(_e5, _e36);
    return _e37;
}

float3 value_label_radar_choose(RadarSpokeLabel cur_1, RadarSpokeLabel following_1, float split, float4 prev1_1, float4 prev2_1, RadarSpoke spoke_5)
{
    bool local_187 = (bool)0;
    uint k_27 = 0u;
    uint k_28 = 0u;

    if ((split != 0.0)) {
        const float2 _e9 = value_label_radar_side(cur_1, -(split), spoke_5);
        const bool _e11 = value_label_radar_blocked(_e9, cur_1.size, prev1_1, prev2_1);
        if (!(_e11)) {
            return float3(_e9, 0.0);
        }
    }
    const bool _e15 = value_label_radar_flips(cur_1, spoke_5);
    const float2 _e20 = value_label_radar_along(cur_1, (_e15 ? -(spoke_5.u) : spoke_5.u));
    const bool _e22 = value_label_radar_blocked(_e20, cur_1.size, prev1_1, prev2_1);
    if (!(_e22)) {
        if (following_1.valid) {
            const bool _e27 = value_label_radar_splits(cur_1, _e20, following_1, spoke_5);
            local_187 = _e27;
        } else {
            local_187 = false;
        }
        bool _e29 = local_187;
        if (_e29) {
            uint2 loop_bound_31 = uint2(4294967295u, 4294967295u);
            bool loop_init_29 = true;
            while(true) {
                if (all(loop_bound_31 == uint2(0u, 0u))) { break; }
                loop_bound_31 -= uint2(loop_bound_31.y == 0u, 1u);
                if (!loop_init_29) {
                    uint _e46 = k_27;
                    k_27 = (_e46 + 1u);
                }
                loop_init_29 = false;
                uint _e32 = k_27;
                if ((_e32 < 2u)) {
                } else {
                    break;
                }
                {
                    uint _e35 = k_27;
                    float s_18 = ((_e35 == 1u) ? -1.0 : 1.0);
                    const float2 _e41 = value_label_radar_side(cur_1, s_18, spoke_5);
                    const bool _e43 = value_label_radar_blocked(_e41, cur_1.size, prev1_1, prev2_1);
                    if (!(_e43)) {
                        return float3(_e41, s_18);
                    }
                }
            }
        }
        return float3(_e20, 0.0);
    }
    if (!(_e15)) {
        const float2 _e54 = value_label_radar_along(cur_1, -(spoke_5.u));
        const bool _e56 = value_label_radar_blocked(_e54, cur_1.size, prev1_1, prev2_1);
        if (!(_e56)) {
            return float3(_e54, 0.0);
        }
    }
    uint2 loop_bound_32 = uint2(4294967295u, 4294967295u);
    bool loop_init_30 = true;
    while(true) {
        if (all(loop_bound_32 == uint2(0u, 0u))) { break; }
        loop_bound_32 -= uint2(loop_bound_32.y == 0u, 1u);
        if (!loop_init_30) {
            uint _e77 = k_28;
            k_28 = (_e77 + 1u);
        }
        loop_init_30 = false;
        uint _e62 = k_28;
        if ((_e62 < 2u)) {
        } else {
            break;
        }
        {
            uint _e65 = k_28;
            const float2 _e71 = value_label_radar_side(cur_1, ((_e65 == 1u) ? -1.0 : 1.0), spoke_5);
            const bool _e73 = value_label_radar_blocked(_e71, cur_1.size, prev1_1, prev2_1);
            if (!(_e73)) {
                return float3(_e71, 0.0);
            }
        }
    }
    return float3(_e20, 0.0);
}

RadarSpoke ConstructRadarSpoke(float2 arg0, float2 arg1, float2 arg2) {
    RadarSpoke ret = (RadarSpoke)0;
    ret.inner = arg0;
    ret.u = arg1;
    ret.n = arg2;
    return ret;
}

ValueLabelBox value_label_radar(uint row_42, float2 size_16)
{
    float2 ends_1[2] = (float2[2])0;
    uint k_29 = 0u;
    bool local_188 = (bool)0;
    bool local_189 = (bool)0;
    float4 prev1_2 = (float4)0;
    float4 prev2_2 = (float4)0;
    float split_1 = 0.0;
    RadarSpokeLabel cur_2 = (RadarSpokeLabel)0;
    bool started = false;
    uint step_ = 0u;

    Transform tf_5 = transform;
    uint _e6 = category_params.count;
    if ((row_42 >= _e6)) {
        const ValueLabelBox _e8 = value_label_hidden();
        const ValueLabelBox valuelabelbox_19 = _e8;
        return valuelabelbox_19;
    }
    uint _e11 = category_params.positions;
    const float2 _e12 = category_pair(_e11, row_42);
    const bool _e13 = category_finite(_e12);
    if (!(_e13)) {
        const ValueLabelBox _e15 = value_label_hidden();
        const ValueLabelBox valuelabelbox_20 = _e15;
        return valuelabelbox_20;
    }
    uint2 loop_bound_33 = uint2(4294967295u, 4294967295u);
    bool loop_init_31 = true;
    while(true) {
        if (all(loop_bound_33 == uint2(0u, 0u))) { break; }
        loop_bound_33 -= uint2(loop_bound_33.y == 0u, 1u);
        if (!loop_init_31) {
            uint _e48 = k_29;
            k_29 = (_e48 + 1u);
        }
        loop_init_31 = false;
        uint _e19 = k_29;
        if ((_e19 < 2u)) {
        } else {
            break;
        }
        {
            uint _e22 = k_29;
            bool outer_end = (_e22 == 1u);
            float _e28 = transform.data_min.y;
            float _e32 = transform.data_min_lo.y;
            float _e37 = transform.data_max.y;
            float _e41 = transform.data_max_lo.y;
            float2 y_5 = (outer_end ? float2(_e37, _e41) : float2(_e28, _e32));
            uint _e44 = k_29;
            const float2 _e46 = data_to_ndc(tf_5, _e12, y_5);
            const float2 _e47 = category_px(_e46);
            ends_1[min(uint(_e44), 1u)] = _e47;
        }
    }
    float2 inner_2 = ends_1[0];
    float2 outer_5 = ends_1[1];
    float2 along_11 = (outer_5 - inner_2);
    if (!(!((dot(along_11, along_11) > 0.0)))) {
        const bool _e64 = bar_finite(inner_2.x);
        local_188 = !(_e64);
    } else {
        local_188 = true;
    }
    bool _e67 = local_188;
    if (!(_e67)) {
        const bool _e72 = bar_finite(inner_2.y);
        local_189 = !(_e72);
    } else {
        local_189 = true;
    }
    bool _e75 = local_189;
    if (_e75) {
        const ValueLabelBox _e76 = value_label_hidden();
        const ValueLabelBox valuelabelbox_21 = _e76;
        return valuelabelbox_21;
    }
    float2 u_4 = normalize(along_11);
    RadarSpoke spoke_6 = ConstructRadarSpoke(inner_2, u_4, float2(u_4.y, -(u_4.x)));
    uint own = value_label.shape.z;
    const float4 _e87 = value_label_no_rect();
    prev1_2 = _e87;
    const float4 _e89 = value_label_no_rect();
    prev2_2 = _e89;
    const RadarSpokeLabel _e93 = value_label_radar_none();
    cur_2 = _e93;
    uint2 loop_bound_34 = uint2(4294967295u, 4294967295u);
    bool loop_init_32 = true;
    while(true) {
        if (all(loop_bound_34 == uint2(0u, 0u))) { break; }
        loop_bound_34 -= uint2(loop_bound_34.y == 0u, 1u);
        if (!loop_init_32) {
            uint _e129 = step_;
            step_ = (_e129 + 1u);
        }
        loop_init_32 = false;
        uint _e99 = step_;
        uint _e103 = value_label.shape.w;
        if ((_e99 <= _e103)) {
        } else {
            break;
        }
        {
            RadarSpokeLabel _e105 = cur_2;
            const RadarSpokeLabel _e106 = value_label_radar_next(_e105, row_42, _e12, spoke_6);
            bool _e107 = started;
            if (!(_e107)) {
                started = true;
                cur_2 = _e106;
                continue;
            }
            bool _e111 = cur_2.valid;
            if (!(_e111)) {
                break;
            }
            RadarSpokeLabel _e113 = cur_2;
            float _e114 = split_1;
            float4 _e115 = prev1_2;
            float4 _e116 = prev2_2;
            const float3 _e117 = value_label_radar_choose(_e113, _e106, _e114, _e115, _e116, spoke_6);
            uint _e119 = cur_2.member;
            if ((_e119 == own)) {
                const ValueLabelBox _e122 = value_label_box_at(row_42, _e117.xy, size_16);
                const ValueLabelBox valuelabelbox_22 = _e122;
                return valuelabelbox_22;
            }
            float4 _e123 = prev1_2;
            prev2_2 = _e123;
            float2 _e126 = cur_2.size;
            const float4 _e127 = value_label_rect(_e117.xy, _e126);
            prev1_2 = _e127;
            split_1 = _e117.z;
            cur_2 = _e106;
        }
    }
    const ValueLabelBox _e132 = value_label_hidden();
    const ValueLabelBox valuelabelbox_23 = _e132;
    return valuelabelbox_23;
}

ValueLabelBox value_label_place(uint row_43)
{
    bool local_190 = (bool)0;

    uint _e4 = value_label.shape.y;
    if ((row_43 >= _e4)) {
        const ValueLabelBox _e6 = value_label_hidden();
        const ValueLabelBox valuelabelbox_24 = _e6;
        return valuelabelbox_24;
    }
    uint _e10 = value_label.shape.z;
    const float4 _e11 = value_label_cell(_e10, row_43);
    const float _e13 = value_label_height();
    float2 size_18 = float2(_e11.x, _e13);
    if (!(!((size_18.x > 0.0)))) {
        local_190 = !((size_18.y > 0.0));
    } else {
        local_190 = true;
    }
    bool _e27 = local_190;
    if (_e27) {
        const ValueLabelBox _e28 = value_label_hidden();
        const ValueLabelBox valuelabelbox_25 = _e28;
        return valuelabelbox_25;
    }
    uint kind_3 = value_label.shape.x;
    if ((kind_3 == VALUE_LABEL_KIND_BARS)) {
        const ValueLabelBox _e37 = value_label_bar(row_43, size_18, naga_f2u32(_e11.y));
        const ValueLabelBox valuelabelbox_26 = _e37;
        return valuelabelbox_26;
    }
    if ((kind_3 == VALUE_LABEL_KIND_BOXES)) {
        const ValueLabelBox _e40 = value_label_box_plot(row_43, size_18);
        const ValueLabelBox valuelabelbox_27 = _e40;
        return valuelabelbox_27;
    }
    if ((kind_3 == VALUE_LABEL_KIND_RADAR)) {
        const ValueLabelBox _e43 = value_label_radar(row_43, size_18);
        const ValueLabelBox valuelabelbox_28 = _e43;
        return valuelabelbox_28;
    }
    if ((kind_3 == VALUE_LABEL_KIND_RANGE)) {
        const ValueLabelBox _e48 = value_label_range_bar(row_43, size_18, naga_f2u32(_e11.y));
        const ValueLabelBox valuelabelbox_29 = _e48;
        return valuelabelbox_29;
    }
    const ValueLabelBox _e49 = value_label_hidden();
    const ValueLabelBox valuelabelbox_30 = _e49;
    return valuelabelbox_30;
}

float2 value_label_ndc(float2 p_34)
{
    float _e5 = transform.pixel_to_ndc.x;
    float _e13 = transform.pixel_to_ndc.y;
    return float2(((p_34.x * _e5) - 1.0), (1.0 - (p_34.y * _e13)));
}

bool value_label_contrast()
{
    float _e3 = value_label.selection.z;
    return (_e3 > 0.5);
}

void value_label_under(uint row_44, inout ValueLabelOut out_37)
{
    bool local_191 = (bool)0;

    uint _e5 = value_label.shape.x;
    if ((_e5 != VALUE_LABEL_KIND_RANGE)) {
        return;
    }
    const ResolvedBarStyle _e8 = category_geometry_style();
    const RangeBar _e9 = range_bar(row_44, _e8);
    if (!(_e9.valid)) {
        return;
    }
    out_37.bar = _e9.rect;
    float4 _e16 = value_label.ink_base;
    const float4 _e17 = range_fill(row_44, _e9, _e16);
    out_37.under = float4((_e17.xyz / (max(_e17.w, 1e-6)).xxx), 1.0);
    const RangeSplit _e27 = range_progress(row_44, _e9);
    const BarStyleSlot _e29 = range_slot(RANGE_SLOT_PROGRESS);
    bool has_opacity_1 = ((naga_f2u32(_e29.params.w) & BAR_STYLE_MASK_WIDTH_RATIO) != 0u);
    if (_e27.ok) {
        local_191 = has_opacity_1;
    } else {
        local_191 = false;
    }
    bool _e41 = local_191;
    if (_e41) {
        uint _e57 = category_params.horizontal;
        out_37.split = float4(_e27.along, ((_e9.end_px > _e9.start_px) ? 1.0 : -1.0), clamp(_e29.params.z, 0.0, 1.0), ((_e57 != 0u) ? 1.0 : 0.0));
        return;
    } else {
        return;
    }
}

float value_label_luminance(float3 c_2)
{
    float3 lin = ((c_2 <= (0.04045).xxx) ? (c_2 / (12.92).xxx) : pow(((c_2 + (0.055).xxx) / (1.055).xxx), (2.4).xxx));
    return dot(lin, float3(0.2126, 0.7152, 0.0722));
}

float3 value_label_ink(float3 under_1)
{
    const float _e1 = value_label_luminance(under_1);
    float4 _e4 = value_label.ink_dark;
    float3 dark = _e4.xyz;
    float4 _e8 = value_label.ink_light;
    float3 light_2 = _e8.xyz;
    const float _e10 = value_label_luminance(dark);
    const float _e11 = value_label_luminance(light_2);
    float cd = ((max(_e1, _e10) + 0.05) / (min(_e1, _e10) + 0.05));
    float cl = ((max(_e1, _e11) + 0.05) / (min(_e1, _e11) + 0.05));
    return ((cl > cd) ? light_2 : dark);
}

float4 value_label_selection_rect(ValueLabelBox place_8)
{
    float pad_4 = value_label.selection.y;
    return (place_8.rect + float4(-(pad_4), -(pad_4), pad_4, pad_4));
}

float value_label_rect_distance(float2 p_35, float4 rect_4)
{
    float2 half_7 = ((rect_4.zw - rect_4.xy) * 0.5);
    float2 q_12 = (abs((p_35 - ((rect_4.xy + rect_4.zw) * 0.5))) - half_7);
    return (length(max(q_12, (0.0).xx)) + min(max(q_12.x, q_12.y), 0.0));
}

DataPickCandidate value_label_pick(uint row_45)
{
    bool local_192 = (bool)0;
    bool local_193 = (bool)0;

    const ValueLabelBox _e1 = value_label_place(row_45);
    if (!(_e1.valid)) {
        const DataPickCandidate _e4 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_21 = _e4;
        return datapickcandidate_21;
    }
    float4 _e7 = data_pick_query.cursor_ndc_t;
    const float2 _e9 = category_px(_e7.xy);
    const float4 _e10 = value_label_selection_rect(_e1);
    const float _e11 = value_label_rect_distance(_e9, _e10);
    float distance_px_2 = max(_e11, 0.0);
    const bool _e14 = data_pick_finite(distance_px_2);
    if (!(!(_e14))) {
        float _e22 = data_pick_query.limits.x;
        const bool _e23 = data_pick_finite(_e22);
        local_192 = !(_e23);
    } else {
        local_192 = true;
    }
    bool _e26 = local_192;
    if (!(_e26)) {
        float _e33 = data_pick_query.limits.x;
        local_193 = (distance_px_2 > max(_e33, 0.0));
    } else {
        local_193 = true;
    }
    bool _e38 = local_193;
    if (_e38) {
        const DataPickCandidate _e39 = data_pick_invalid();
        const DataPickCandidate datapickcandidate_22 = _e39;
        return datapickcandidate_22;
    }
    uint _e44 = data_pick_query.data.y;
    const DataPickCandidate datapickcandidate_23 = ConstructDataPickCandidate(1u, _e44, DATA_PICK_KIND_VALUE_LABEL, row_45, 0u, 0u, distance_px_2, row_45);
    return datapickcandidate_23;
}

VertexOutput_vs_category_bars vs_category_bars(uint vi : SV_VertexID, uint row : SV_InstanceID)
{
    const ResolvedBarStyle _e2 = category_base_style();
    const ResolvedBarStyle _e3 = resolve_bar_style(_e2, row);
    const CategoryVsOut _e4 = category_vertex(vi, row, _e3);
    const CategoryVsOut categoryvsout_2 = _e4;
    const VertexOutput_vs_category_bars categoryvsout_2_ = { categoryvsout_2.local, categoryvsout_2.rect, categoryvsout_2.radii, categoryvsout_2.fill, categoryvsout_2.outline_color, categoryvsout_2.material, categoryvsout_2.metrics, categoryvsout_2.wedge, categoryvsout_2.arc, categoryvsout_2.pos };
    return categoryvsout_2_;
}

float4 fs_category_bars(FragmentInput_fs_category_bars fragmentinput_fs_category_bars) : SV_Target0
{
    CategoryVsOut in_ = { fragmentinput_fs_category_bars.pos_1, fragmentinput_fs_category_bars.local_195, fragmentinput_fs_category_bars.rect_6, fragmentinput_fs_category_bars.radii_2, fragmentinput_fs_category_bars.fill_2, fragmentinput_fs_category_bars.outline_color_1, fragmentinput_fs_category_bars.material_1, fragmentinput_fs_category_bars.metrics_1, fragmentinput_fs_category_bars.wedge_1, fragmentinput_fs_category_bars.arc_1 };
    const CategoryBar _e1 = category_fragment_bar(in_);
    float2 p_44 = in_.local;
    const bool _e3 = category_bar_unowned(p_44, _e1);
    if (_e3) {
        discard;
    }
    const float2 _e6 = category_coverage(p_44, _e1, in_.metrics.x);
    if ((_e6.x <= 0.0)) {
        discard;
    }
    float fill_alpha_2 = max(in_.fill.w, 1e-6);
    uint _e50 = category_params.horizontal;
    float _e57 = category_params.scale;
    Bar shaded_2 = ConstructBar(in_.rect, in_.radii, float4((in_.fill.xyz / (fill_alpha_2).xxx), in_.fill.w), ConstructMaterial(float4(in_.material.x, CATEGORY_BAR_ROUGHNESS, in_.material.y, in_.material.z), float4(in_.material.w, in_.metrics.z, 0.0, 0.0)), float4(((in_.metrics.x > 0.0) ? 1.0 : 0.0), in_.metrics.x, float(_e50), 0.0), in_.outline_color, float4(0.0, _e57, in_.metrics.w, 0.0));
    float outline_alpha_1 = in_.outline_color.w;
    float3 outline_rgb_1 = (in_.outline_color.xyz / (max(outline_alpha_1, 1e-6)).xxx);
    const float3 _e72 = bar_surface(p_44, shaded_2);
    float3 c_5 = lerp(_e72, outline_rgb_1, ((outline_alpha_1 * _e6.y) / max(_e6.x, 0.001)));
    return float4((c_5 * _e6.x), _e6.x);
}

VertexOutput_vs_category_bar_selection vs_category_bar_selection(uint vi_1 : SV_VertexID, uint row_1 : SV_InstanceID)
{
    CategoryVsOut out_ = (CategoryVsOut)0;

    const ResolvedBarStyle _e2 = category_base_style();
    const ResolvedBarStyle _e3 = resolve_bar_style(_e2, row_1);
    const CategoryVsOut _e4 = category_vertex(vi_1, row_1, _e3);
    out_ = _e4;
    float4 _e9 = style.color_premul;
    out_.fill = _e9;
    float _e14 = style.line_width_px;
    out_.metrics.x = max(_e14, 0.0);
    CategoryVsOut _e17 = out_;
    const CategoryVsOut categoryvsout_3 = _e17;
    const VertexOutput_vs_category_bar_selection categoryvsout_3_ = { categoryvsout_3.local, categoryvsout_3.rect, categoryvsout_3.radii, categoryvsout_3.fill, categoryvsout_3.outline_color, categoryvsout_3.material, categoryvsout_3.metrics, categoryvsout_3.wedge, categoryvsout_3.arc, categoryvsout_3.pos };
    return categoryvsout_3_;
}

float4 fs_category_bar_selection(FragmentInput_fs_category_bar_selection fragmentinput_fs_category_bar_selection) : SV_Target0
{
    CategoryVsOut in_1 = { fragmentinput_fs_category_bar_selection.pos_3, fragmentinput_fs_category_bar_selection.local_197, fragmentinput_fs_category_bar_selection.rect_8, fragmentinput_fs_category_bar_selection.radii_4, fragmentinput_fs_category_bar_selection.fill_4, fragmentinput_fs_category_bar_selection.outline_color_3, fragmentinput_fs_category_bar_selection.material_3, fragmentinput_fs_category_bar_selection.metrics_3, fragmentinput_fs_category_bar_selection.wedge_3, fragmentinput_fs_category_bar_selection.arc_3 };
    const CategoryBar _e1 = category_fragment_bar(in_1);
    float2 p_45 = in_1.local;
    const bool _e3 = category_bar_unowned(p_45, _e1);
    if (_e3) {
        discard;
    }
    const float2 _e6 = category_coverage(p_45, _e1, in_1.metrics.x);
    if ((_e6.x <= 0.0)) {
        discard;
    }
    float4 ring_4 = (in_1.fill * _e6.y);
    float3 brighten = ((max(in_1.metrics.y, 0.0) * max((_e6.x - _e6.y), 0.0))).xxx;
    return float4((ring_4.xyz + brighten), ring_4.w);
}

[numthreads(64, 1, 1)]
void pick_category_bar(uint local_index : SV_GroupIndex, uint3 workgroup_id : SV_GroupID, uint3 groups : SV_GroupID)
{
    if (local_index == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index);
    const uint _e3 = data_pick_group(workgroup_id, groups);
    const uint _e4 = data_pick_row(_e3, local_index);
    const DataPickCandidate _e5 = data_pick_invalid();
    best = _e5;
    uint _e9 = category_params.count;
    if ((_e4 < _e9)) {
        const DataPickCandidate _e11 = category_pick_bar(_e4);
        DataPickCandidate _e12 = best;
        const bool _e13 = data_pick_better(_e11, _e12);
        if (_e13) {
            best = _e11;
        }
    }
    DataPickCandidate _e14 = best;
    data_pick_store(local_index, _e3, _e14);
    return;
}

VertexOutput_vs_box_plot vs_box_plot(uint vi_2 : SV_VertexID, uint row_2 : SV_InstanceID)
{
    bool local = (bool)0;
    BoxVsOut out_1 = (BoxVsOut)0;

    uint quad_3 = naga_div(vi_2, BOX_PLOT_QUAD_VERTICES);
    const BoxStats _e4 = box_stats(row_2);
    if (!(_e4.valid)) {
        const BoxVsOut _e7 = box_vs_empty();
        const BoxVsOut boxvsout_5 = _e7;
        const VertexOutput_vs_box_plot boxvsout_5_ = { boxvsout_5.local, boxvsout_5.rect, boxvsout_5.radii, boxvsout_5.fill, boxvsout_5.outline_color, boxvsout_5.material, boxvsout_5.metrics, boxvsout_5.notch, boxvsout_5.draws, boxvsout_5.pos };
        return boxvsout_5_;
    }
    const ResolvedBarStyle _e8 = category_base_style();
    const ResolvedBarStyle _e9 = box_body_style(_e8, row_2);
    const BoxLayout _e10 = box_layout(_e4, _e9);
    if (!(_e10.valid)) {
        const BoxVsOut _e13 = box_vs_empty();
        const BoxVsOut boxvsout_6 = _e13;
        const VertexOutput_vs_box_plot boxvsout_6_ = { boxvsout_6.local, boxvsout_6.rect, boxvsout_6.radii, boxvsout_6.fill, boxvsout_6.outline_color, boxvsout_6.material, boxvsout_6.metrics, boxvsout_6.notch, boxvsout_6.draws, boxvsout_6.pos };
        return boxvsout_6_;
    }
    const BoxBody _e14 = box_body(_e4, _e10, _e9);
    if ((quad_3 == BOX_QUAD_BODY)) {
        const BoxVsOut _e17 = box_body_vertex(vi_2, row_2, _e4, _e10, _e14, _e9);
        const BoxVsOut boxvsout_7 = _e17;
        const VertexOutput_vs_box_plot boxvsout_7_ = { boxvsout_7.local, boxvsout_7.rect, boxvsout_7.radii, boxvsout_7.fill, boxvsout_7.outline_color, boxvsout_7.material, boxvsout_7.metrics, boxvsout_7.notch, boxvsout_7.draws, boxvsout_7.pos };
        return boxvsout_7_;
    }
    if (!((quad_3 == BOX_QUAD_MEAN))) {
        local = (quad_3 >= BOX_QUAD_OUTLIERS);
    } else {
        local = true;
    }
    bool _e26 = local;
    if (_e26) {
        const ResolvedBarStyle _e27 = box_markers_style(row_2);
        if ((quad_3 == BOX_QUAD_MEAN)) {
            const BoxMarker _e30 = box_mean(_e4, _e10, _e27);
            const BoxVsOut _e32 = box_marker_vertex(vi_2, _e30, _e27.fill_color_premul);
            const BoxVsOut boxvsout_8 = _e32;
            const VertexOutput_vs_box_plot boxvsout_8_ = { boxvsout_8.local, boxvsout_8.rect, boxvsout_8.radii, boxvsout_8.fill, boxvsout_8.outline_color, boxvsout_8.material, boxvsout_8.metrics, boxvsout_8.notch, boxvsout_8.draws, boxvsout_8.pos };
            return boxvsout_8_;
        }
        const BoxMarker _e35 = box_outlier(_e4, _e10, _e27, row_2, (quad_3 - BOX_QUAD_OUTLIERS));
        const BoxVsOut _e37 = box_marker_vertex(vi_2, _e35, _e27.border_color_premul);
        const BoxVsOut boxvsout_9 = _e37;
        const VertexOutput_vs_box_plot boxvsout_9_ = { boxvsout_9.local, boxvsout_9.rect, boxvsout_9.radii, boxvsout_9.fill, boxvsout_9.outline_color, boxvsout_9.material, boxvsout_9.metrics, boxvsout_9.notch, boxvsout_9.draws, boxvsout_9.pos };
        return boxvsout_9_;
    }
    const ResolvedBarStyle _e38 = box_strokes_style(row_2);
    const BoxStroke _e39 = box_stroke(quad_3, _e4, _e10, _e14, _e38);
    const BoxVsOut _e40 = box_vs_empty();
    out_1 = _e40;
    out_1.fill = ((quad_3 == BOX_QUAD_MEDIAN) ? _e38.fill_color_premul : _e38.border_color_premul);
    if (!(_e39.enabled)) {
        BoxVsOut _e50 = out_1;
        const BoxVsOut boxvsout_10 = _e50;
        const VertexOutput_vs_box_plot boxvsout_10_ = { boxvsout_10.local, boxvsout_10.rect, boxvsout_10.radii, boxvsout_10.fill, boxvsout_10.outline_color, boxvsout_10.material, boxvsout_10.metrics, boxvsout_10.notch, boxvsout_10.draws, boxvsout_10.pos };
        return boxvsout_10_;
    }
    const ErrorBarCorner _e51 = errorbar_corner(vi_2);
    ErrorBarSegment g_5 = _e39.segment;
    Transform _e54 = transform;
    const float2 _e59 = errorbar_corner_ndc(_e54, g_5, _e51.at_a, (_e51.side * g_5.half_stroke));
    out_1.pos = float4(_e59, 0.0, 1.0);
    const float2 _e65 = category_px(_e59);
    out_1.local = _e65;
    BoxVsOut _e66 = out_1;
    const BoxVsOut boxvsout_11 = _e66;
    const VertexOutput_vs_box_plot boxvsout_11_ = { boxvsout_11.local, boxvsout_11.rect, boxvsout_11.radii, boxvsout_11.fill, boxvsout_11.outline_color, boxvsout_11.material, boxvsout_11.metrics, boxvsout_11.notch, boxvsout_11.draws, boxvsout_11.pos };
    return boxvsout_11_;
}

float4 fs_box_plot(FragmentInput_fs_box_plot fragmentinput_fs_box_plot) : SV_Target0
{
    BoxVsOut in_2 = { fragmentinput_fs_box_plot.pos_5, fragmentinput_fs_box_plot.local_199, fragmentinput_fs_box_plot.rect_10, fragmentinput_fs_box_plot.radii_6, fragmentinput_fs_box_plot.fill_6, fragmentinput_fs_box_plot.outline_color_5, fragmentinput_fs_box_plot.material_5, fragmentinput_fs_box_plot.metrics_5, fragmentinput_fs_box_plot.notch_1, fragmentinput_fs_box_plot.draws_1 };
    bool filled_4 = (in_2.metrics.w > 0.5);
    const float _e14 = shape_distance(naga_f2u32(in_2.rect.w), (in_2.local - in_2.rect.xy), in_2.rect.z, filled_4);
    float aa = fwidth(_e14);
    if ((in_2.draws == BOX_DRAW_BODY)) {
        const float4 _e19 = box_body_color(in_2);
        if ((_e19.w <= 0.0)) {
            discard;
        }
        return _e19;
    }
    if ((in_2.draws == BOX_DRAW_MARKER)) {
        const float _e27 = marker_edge(_e14, filled_4);
        float alpha = (1.0 - smoothstep(-(aa), aa, _e27));
        if ((alpha <= 0.0)) {
            discard;
        }
        return (in_2.fill * alpha);
    }
    return in_2.fill;
}

VertexOutput_vs_box_plot_selection vs_box_plot_selection(uint vi_3 : SV_VertexID, uint row_3 : SV_InstanceID)
{
    BoxVsOut out_2 = (BoxVsOut)0;

    const BoxStats _e2 = box_stats(row_3);
    if (!(_e2.valid)) {
        const BoxVsOut _e5 = box_vs_empty();
        const BoxVsOut boxvsout_12 = _e5;
        const VertexOutput_vs_box_plot_selection boxvsout_12_ = { boxvsout_12.local, boxvsout_12.rect, boxvsout_12.radii, boxvsout_12.fill, boxvsout_12.outline_color, boxvsout_12.material, boxvsout_12.metrics, boxvsout_12.notch, boxvsout_12.draws, boxvsout_12.pos };
        return boxvsout_12_;
    }
    const ResolvedBarStyle _e6 = category_base_style();
    const ResolvedBarStyle _e7 = box_body_style(_e6, row_3);
    const BoxLayout _e8 = box_layout(_e2, _e7);
    if (!(_e8.valid)) {
        const BoxVsOut _e11 = box_vs_empty();
        const BoxVsOut boxvsout_13 = _e11;
        const VertexOutput_vs_box_plot_selection boxvsout_13_ = { boxvsout_13.local, boxvsout_13.rect, boxvsout_13.radii, boxvsout_13.fill, boxvsout_13.outline_color, boxvsout_13.material, boxvsout_13.metrics, boxvsout_13.notch, boxvsout_13.draws, boxvsout_13.pos };
        return boxvsout_13_;
    }
    const BoxBody _e12 = box_body(_e2, _e8, _e7);
    const BoxVsOut _e13 = box_body_vertex(vi_3, row_3, _e2, _e8, _e12, _e7);
    out_2 = _e13;
    float4 _e18 = style.color_premul;
    out_2.fill = _e18;
    float _e23 = style.line_width_px;
    out_2.metrics.x = max(_e23, 0.0);
    BoxVsOut _e26 = out_2;
    const BoxVsOut boxvsout_14 = _e26;
    const VertexOutput_vs_box_plot_selection boxvsout_14_ = { boxvsout_14.local, boxvsout_14.rect, boxvsout_14.radii, boxvsout_14.fill, boxvsout_14.outline_color, boxvsout_14.material, boxvsout_14.metrics, boxvsout_14.notch, boxvsout_14.draws, boxvsout_14.pos };
    return boxvsout_14_;
}

float4 fs_box_plot_selection(FragmentInput_fs_box_plot_selection fragmentinput_fs_box_plot_selection) : SV_Target0
{
    BoxVsOut in_3 = { fragmentinput_fs_box_plot_selection.pos_7, fragmentinput_fs_box_plot_selection.local_201, fragmentinput_fs_box_plot_selection.rect_12, fragmentinput_fs_box_plot_selection.radii_8, fragmentinput_fs_box_plot_selection.fill_8, fragmentinput_fs_box_plot_selection.outline_color_7, fragmentinput_fs_box_plot_selection.material_7, fragmentinput_fs_box_plot_selection.metrics_7, fragmentinput_fs_box_plot_selection.notch_3, fragmentinput_fs_box_plot_selection.draws_3 };
    const BoxBody _e2 = box_fragment_body(in_3);
    const float2 _e5 = box_body_coverage(in_3.local, _e2, in_3.metrics.x);
    if ((_e5.x <= 0.0)) {
        discard;
    }
    float4 ring_5 = (in_3.fill * _e5.y);
    float3 brighten_1 = ((max(in_3.metrics.y, 0.0) * max((_e5.x - _e5.y), 0.0))).xxx;
    return float4((ring_5.xyz + brighten_1), ring_5.w);
}

[numthreads(64, 1, 1)]
void pick_box_plot(uint local_index_1 : SV_GroupIndex, uint3 workgroup_id_1 : SV_GroupID, uint3 groups_1 : SV_GroupID)
{
    if (local_index_1 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_1 = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index_1);
    const uint _e3 = data_pick_group(workgroup_id_1, groups_1);
    const uint _e4 = data_pick_row(_e3, local_index_1);
    const DataPickCandidate _e5 = data_pick_invalid();
    best_1 = _e5;
    uint _e9 = category_params.count;
    if ((_e4 < _e9)) {
        const DataPickCandidate _e11 = box_pick_row(_e4);
        DataPickCandidate _e12 = best_1;
        const bool _e13 = data_pick_better(_e11, _e12);
        if (_e13) {
            best_1 = _e11;
        }
    }
    DataPickCandidate _e14 = best_1;
    data_pick_store(local_index_1, _e3, _e14);
    return;
}

VertexOutput_vs_range_bars vs_range_bars(uint vi_4 : SV_VertexID, uint row_4 : SV_InstanceID)
{
    uint quad_4 = naga_div(vi_4, BOX_PLOT_QUAD_VERTICES);
    const ResolvedBarStyle _e4 = category_base_style();
    const ResolvedBarStyle _e5 = resolve_bar_style(_e4, row_4);
    const RangeBar _e6 = range_bar(row_4, _e5);
    if (!(_e6.valid)) {
        const RangeVsOut _e9 = range_vs_empty();
        const RangeVsOut rangevsout_5 = _e9;
        const VertexOutput_vs_range_bars rangevsout_5_ = { rangevsout_5.local, rangevsout_5.rect, rangevsout_5.radii, rangevsout_5.fill, rangevsout_5.outline_color, rangevsout_5.material, rangevsout_5.metrics, rangevsout_5.progress, rangevsout_5.draws, rangevsout_5.pos };
        return rangevsout_5_;
    }
    if ((quad_4 == RANGE_QUAD_BODY)) {
        const RangeVsOut _e12 = range_body_vertex(vi_4, row_4, _e6, _e5);
        const RangeVsOut rangevsout_6 = _e12;
        const VertexOutput_vs_range_bars rangevsout_6_ = { rangevsout_6.local, rangevsout_6.rect, rangevsout_6.radii, rangevsout_6.fill, rangevsout_6.outline_color, rangevsout_6.material, rangevsout_6.metrics, rangevsout_6.progress, rangevsout_6.draws, rangevsout_6.pos };
        return rangevsout_6_;
    }
    if ((quad_4 == RANGE_QUAD_WHISKER)) {
        const RangeRect _e15 = range_whisker(row_4, _e6);
        const float4 _e18 = range_slot_fill(RANGE_SLOT_WHISKER, _e5.fill_color_premul);
        const RangeVsOut _e19 = range_flat_vertex(vi_4, _e15, _e18);
        const RangeVsOut rangevsout_7 = _e19;
        const VertexOutput_vs_range_bars rangevsout_7_ = { rangevsout_7.local, rangevsout_7.rect, rangevsout_7.radii, rangevsout_7.fill, rangevsout_7.outline_color, rangevsout_7.material, rangevsout_7.metrics, rangevsout_7.progress, rangevsout_7.draws, rangevsout_7.pos };
        return rangevsout_7_;
    }
    const RangeRect _e20 = range_connector(row_4, _e6, _e5);
    const float4 _e23 = range_slot_fill(RANGE_SLOT_CONNECTOR, _e5.fill_color_premul);
    const RangeVsOut _e24 = range_flat_vertex(vi_4, _e20, _e23);
    const RangeVsOut rangevsout_8 = _e24;
    const VertexOutput_vs_range_bars rangevsout_8_ = { rangevsout_8.local, rangevsout_8.rect, rangevsout_8.radii, rangevsout_8.fill, rangevsout_8.outline_color, rangevsout_8.material, rangevsout_8.metrics, rangevsout_8.progress, rangevsout_8.draws, rangevsout_8.pos };
    return rangevsout_8_;
}

float4 fs_range_bars(FragmentInput_fs_range_bars fragmentinput_fs_range_bars) : SV_Target0
{
    RangeVsOut in_4 = { fragmentinput_fs_range_bars.pos_9, fragmentinput_fs_range_bars.local_203, fragmentinput_fs_range_bars.rect_14, fragmentinput_fs_range_bars.radii_10, fragmentinput_fs_range_bars.fill_10, fragmentinput_fs_range_bars.outline_color_9, fragmentinput_fs_range_bars.material_9, fragmentinput_fs_range_bars.metrics_9, fragmentinput_fs_range_bars.progress_1, fragmentinput_fs_range_bars.draws_5 };
    if ((in_4.draws == RANGE_DRAW_BODY)) {
        const float4 _e4 = range_body_color(in_4);
        if ((_e4.w <= 0.0)) {
            discard;
        }
        return _e4;
    }
    return in_4.fill;
}

VertexOutput_vs_range_bar_selection vs_range_bar_selection(uint vi_5 : SV_VertexID, uint row_5 : SV_InstanceID)
{
    RangeVsOut out_3 = (RangeVsOut)0;

    const ResolvedBarStyle _e2 = category_base_style();
    const ResolvedBarStyle _e3 = resolve_bar_style(_e2, row_5);
    const RangeBar _e4 = range_bar(row_5, _e3);
    if (!(_e4.valid)) {
        const RangeVsOut _e7 = range_vs_empty();
        const RangeVsOut rangevsout_9 = _e7;
        const VertexOutput_vs_range_bar_selection rangevsout_9_ = { rangevsout_9.local, rangevsout_9.rect, rangevsout_9.radii, rangevsout_9.fill, rangevsout_9.outline_color, rangevsout_9.material, rangevsout_9.metrics, rangevsout_9.progress, rangevsout_9.draws, rangevsout_9.pos };
        return rangevsout_9_;
    }
    const RangeVsOut _e8 = range_body_vertex(vi_5, row_5, _e4, _e3);
    out_3 = _e8;
    float4 _e13 = style.color_premul;
    out_3.fill = _e13;
    float _e18 = style.line_width_px;
    out_3.metrics.x = max(_e18, 0.0);
    RangeVsOut _e21 = out_3;
    const RangeVsOut rangevsout_10 = _e21;
    const VertexOutput_vs_range_bar_selection rangevsout_10_ = { rangevsout_10.local, rangevsout_10.rect, rangevsout_10.radii, rangevsout_10.fill, rangevsout_10.outline_color, rangevsout_10.material, rangevsout_10.metrics, rangevsout_10.progress, rangevsout_10.draws, rangevsout_10.pos };
    return rangevsout_10_;
}

float4 fs_range_bar_selection(FragmentInput_fs_range_bar_selection fragmentinput_fs_range_bar_selection) : SV_Target0
{
    RangeVsOut in_5 = { fragmentinput_fs_range_bar_selection.pos_11, fragmentinput_fs_range_bar_selection.local_205, fragmentinput_fs_range_bar_selection.rect_16, fragmentinput_fs_range_bar_selection.radii_12, fragmentinput_fs_range_bar_selection.fill_12, fragmentinput_fs_range_bar_selection.outline_color_11, fragmentinput_fs_range_bar_selection.material_11, fragmentinput_fs_range_bar_selection.metrics_11, fragmentinput_fs_range_bar_selection.progress_3, fragmentinput_fs_range_bar_selection.draws_7 };
    const float2 _e15 = category_coverage(in_5.local, ConstructCategoryBar(true, in_5.rect, in_5.radii, 0u, 0.0, true, (0.0).xxxx, (0.0).xxxx), in_5.metrics.x);
    if ((_e15.x <= 0.0)) {
        discard;
    }
    float4 ring_6 = (in_5.fill * _e15.y);
    float3 brighten_2 = ((max(in_5.metrics.y, 0.0) * max((_e15.x - _e15.y), 0.0))).xxx;
    return float4((ring_6.xyz + brighten_2), ring_6.w);
}

[numthreads(64, 1, 1)]
void pick_range_bar(uint local_index_2 : SV_GroupIndex, uint3 workgroup_id_2 : SV_GroupID, uint3 groups_2 : SV_GroupID)
{
    if (local_index_2 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_2 = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index_2);
    const uint _e3 = data_pick_group(workgroup_id_2, groups_2);
    const uint _e4 = data_pick_row(_e3, local_index_2);
    const DataPickCandidate _e5 = data_pick_invalid();
    best_2 = _e5;
    uint _e9 = category_params.count;
    if ((_e4 < _e9)) {
        const DataPickCandidate _e11 = range_pick_row(_e4);
        DataPickCandidate _e12 = best_2;
        const bool _e13 = data_pick_better(_e11, _e12);
        if (_e13) {
            best_2 = _e11;
        }
    }
    DataPickCandidate _e14 = best_2;
    data_pick_store(local_index_2, _e3, _e14);
    return;
}

VertexOutput_vs_range_links vs_range_links(uint vi_6 : SV_VertexID, uint i : SV_InstanceID)
{
    const float _e2 = range_link_width_px();
    float4 _e7 = style.color_premul;
    const RangeLinkVsOut _e8 = range_link_vertex(vi_6, i, (_e2 * 0.5), _e7);
    const RangeLinkVsOut rangelinkvsout_3 = _e8;
    const VertexOutput_vs_range_links rangelinkvsout_3_ = { rangelinkvsout_3.local, rangelinkvsout_3.link, rangelinkvsout_3.color, rangelinkvsout_3.pos };
    return rangelinkvsout_3_;
}

float4 fs_range_links(FragmentInput_fs_range_links fragmentinput_fs_range_links) : SV_Target0
{
    RangeLinkVsOut in_6 = { fragmentinput_fs_range_links.pos_13, fragmentinput_fs_range_links.local_207, fragmentinput_fs_range_links.link_1, fragmentinput_fs_range_links.color_8 };
    const float _e1 = range_link_coverage(in_6);
    if ((_e1 <= 0.0)) {
        discard;
    }
    return (in_6.color * _e1);
}

VertexOutput_vs_range_link_selection vs_range_link_selection(uint vi_7 : SV_VertexID, uint i_1 : SV_InstanceID)
{
    const float _e2 = range_link_width_px();
    float _e7 = style.line_width_px;
    float half_8 = ((_e2 * 0.5) + max(_e7, 0.0));
    float4 _e13 = style.color_premul;
    const RangeLinkVsOut _e14 = range_link_vertex(vi_7, i_1, half_8, _e13);
    const RangeLinkVsOut rangelinkvsout_4 = _e14;
    const VertexOutput_vs_range_link_selection rangelinkvsout_4_ = { rangelinkvsout_4.local, rangelinkvsout_4.link, rangelinkvsout_4.color, rangelinkvsout_4.pos };
    return rangelinkvsout_4_;
}

float4 fs_range_link_selection(FragmentInput_fs_range_link_selection fragmentinput_fs_range_link_selection) : SV_Target0
{
    RangeLinkVsOut in_7 = { fragmentinput_fs_range_link_selection.pos_15, fragmentinput_fs_range_link_selection.local_209, fragmentinput_fs_range_link_selection.link_3, fragmentinput_fs_range_link_selection.color_10 };
    const float _e1 = range_link_coverage(in_7);
    if ((_e1 <= 0.0)) {
        discard;
    }
    return (in_7.color * _e1);
}

[numthreads(64, 1, 1)]
void pick_range_links(uint local_index_3 : SV_GroupIndex, uint3 workgroup_id_3 : SV_GroupID, uint3 groups_3 : SV_GroupID)
{
    if (local_index_3 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_3 = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index_3);
    const uint _e3 = data_pick_group(workgroup_id_3, groups_3);
    const uint _e4 = data_pick_row(_e3, local_index_3);
    const DataPickCandidate _e5 = data_pick_invalid();
    best_3 = _e5;
    const uint _e7 = range_link_count();
    if ((_e4 < _e7)) {
        const DataPickCandidate _e9 = range_link_pick(_e4);
        DataPickCandidate _e10 = best_3;
        const bool _e11 = data_pick_better(_e9, _e10);
        if (_e11) {
            best_3 = _e9;
        }
    }
    DataPickCandidate _e12 = best_3;
    data_pick_store(local_index_3, _e3, _e12);
    return;
}

VertexOutput_vs_violin vs_violin(uint vi_8 : SV_VertexID, uint inst : SV_InstanceID)
{
    const uint2 _e2 = violin_instance(inst);
    uint _e6 = asuint(category_lanes.Load(0));
    if ((_e2.x >= _e6)) {
        const ViolinVsOut _e8 = violin_vs_empty();
        const ViolinVsOut violinvsout_2 = _e8;
        const VertexOutput_vs_violin violinvsout_2_ = { violinvsout_2.local, violinvsout_2.segment, violinvsout_2.neighbours, violinvsout_2.frame, violinvsout_2.fill, violinvsout_2.outline_color, violinvsout_2.metrics, violinvsout_2.pos };
        return violinvsout_2_;
    }
    const ResolvedBarStyle _e11 = category_geometry_style();
    const ViolinSegment _e12 = violin_segment(_e2.x, _e2.y, _e11);
    if (!(_e12.valid)) {
        const ViolinVsOut _e15 = violin_vs_empty();
        const ViolinVsOut violinvsout_3 = _e15;
        const VertexOutput_vs_violin violinvsout_3_ = { violinvsout_3.local, violinvsout_3.segment, violinvsout_3.neighbours, violinvsout_3.frame, violinvsout_3.fill, violinvsout_3.outline_color, violinvsout_3.metrics, violinvsout_3.pos };
        return violinvsout_3_;
    }
    const ResolvedBarStyle _e18 = violin_style(_e2.x, _e12.group);
    const ViolinSegment _e21 = violin_segment(_e2.x, _e2.y, _e18);
    if (!(_e21.valid)) {
        const ViolinVsOut _e24 = violin_vs_empty();
        const ViolinVsOut violinvsout_4 = _e24;
        const VertexOutput_vs_violin violinvsout_4_ = { violinvsout_4.local, violinvsout_4.segment, violinvsout_4.neighbours, violinvsout_4.frame, violinvsout_4.fill, violinvsout_4.outline_color, violinvsout_4.metrics, violinvsout_4.pos };
        return violinvsout_4_;
    }
    const ViolinVsOut _e29 = violin_vertex(vi_8, _e2.x, _e21, _e18, max(_e18.border_width_px, 0.0));
    const ViolinVsOut violinvsout_5 = _e29;
    const VertexOutput_vs_violin violinvsout_5_ = { violinvsout_5.local, violinvsout_5.segment, violinvsout_5.neighbours, violinvsout_5.frame, violinvsout_5.fill, violinvsout_5.outline_color, violinvsout_5.metrics, violinvsout_5.pos };
    return violinvsout_5_;
}

float4 fs_violin(FragmentInput_fs_violin fragmentinput_fs_violin) : SV_Target0
{
    ViolinVsOut in_8 = { fragmentinput_fs_violin.pos_17, fragmentinput_fs_violin.local_211, fragmentinput_fs_violin.segment_1, fragmentinput_fs_violin.neighbours_1, fragmentinput_fs_violin.frame_2, fragmentinput_fs_violin.fill_14, fragmentinput_fs_violin.outline_color_13, fragmentinput_fs_violin.metrics_13 };
    const float2 _e4 = violin_coverage(in_8.local, in_8, in_8.metrics.x);
    if ((_e4.x <= 0.0)) {
        discard;
    }
    float4 fill_24 = (in_8.fill * max((_e4.x - _e4.y), 0.0));
    float4 ring_7 = (in_8.outline_color + (in_8.fill * (1.0 - in_8.outline_color.w)));
    return (fill_24 + (ring_7 * _e4.y));
}

VertexOutput_vs_violin_selection vs_violin_selection(uint vi_9 : SV_VertexID, uint inst_1 : SV_InstanceID)
{
    bool local_1 = (bool)0;
    bool local_2 = (bool)0;
    ViolinVsOut out_4 = (ViolinVsOut)0;

    const uint2 _e2 = violin_instance(inst_1);
    uint _e6 = asuint(category_lanes.Load(0));
    if ((_e2.x >= _e6)) {
        const ViolinVsOut _e8 = violin_vs_empty();
        const ViolinVsOut violinvsout_6 = _e8;
        const VertexOutput_vs_violin_selection violinvsout_6_ = { violinvsout_6.local, violinvsout_6.segment, violinvsout_6.neighbours, violinvsout_6.frame, violinvsout_6.fill, violinvsout_6.outline_color, violinvsout_6.metrics, violinvsout_6.pos };
        return violinvsout_6_;
    }
    uint half_9 = style.primitive_flags;
    if ((half_9 != 0u)) {
        const uint _e18 = violin_lane(_e2.x, VIOLIN_HALF_SIDE);
        local_1 = (half_9 != _e18);
    } else {
        local_1 = false;
    }
    bool _e21 = local_1;
    if (_e21) {
        const ViolinVsOut _e22 = violin_vs_empty();
        const ViolinVsOut violinvsout_7 = _e22;
        const VertexOutput_vs_violin_selection violinvsout_7_ = { violinvsout_7.local, violinvsout_7.segment, violinvsout_7.neighbours, violinvsout_7.frame, violinvsout_7.fill, violinvsout_7.outline_color, violinvsout_7.metrics, violinvsout_7.pos };
        return violinvsout_7_;
    }
    uint _e26 = style.dash_len;
    const ResolvedBarStyle _e27 = violin_style(_e2.x, _e26);
    const ViolinSegment _e30 = violin_segment(_e2.x, _e2.y, _e27);
    if (!(!(_e30.valid))) {
        uint _e39 = style.dash_len;
        local_2 = (_e30.group != _e39);
    } else {
        local_2 = true;
    }
    bool _e42 = local_2;
    if (_e42) {
        const ViolinVsOut _e43 = violin_vs_empty();
        const ViolinVsOut violinvsout_8 = _e43;
        const VertexOutput_vs_violin_selection violinvsout_8_ = { violinvsout_8.local, violinvsout_8.segment, violinvsout_8.neighbours, violinvsout_8.frame, violinvsout_8.fill, violinvsout_8.outline_color, violinvsout_8.metrics, violinvsout_8.pos };
        return violinvsout_8_;
    }
    float _e47 = style.line_width_px;
    const ViolinVsOut _e50 = violin_vertex(vi_9, _e2.x, _e30, _e27, max(_e47, 0.0));
    out_4 = _e50;
    float4 _e55 = style.color_premul;
    out_4.fill = _e55;
    ViolinVsOut _e56 = out_4;
    const ViolinVsOut violinvsout_9 = _e56;
    const VertexOutput_vs_violin_selection violinvsout_9_ = { violinvsout_9.local, violinvsout_9.segment, violinvsout_9.neighbours, violinvsout_9.frame, violinvsout_9.fill, violinvsout_9.outline_color, violinvsout_9.metrics, violinvsout_9.pos };
    return violinvsout_9_;
}

float4 fs_violin_selection(FragmentInput_fs_violin_selection fragmentinput_fs_violin_selection) : SV_Target0
{
    ViolinVsOut in_9 = { fragmentinput_fs_violin_selection.pos_19, fragmentinput_fs_violin_selection.local_213, fragmentinput_fs_violin_selection.segment_3, fragmentinput_fs_violin_selection.neighbours_3, fragmentinput_fs_violin_selection.frame_4, fragmentinput_fs_violin_selection.fill_16, fragmentinput_fs_violin_selection.outline_color_15, fragmentinput_fs_violin_selection.metrics_15 };
    const float2 _e4 = violin_coverage(in_9.local, in_9, in_9.metrics.x);
    if ((_e4.x <= 0.0)) {
        discard;
    }
    float4 ring_8 = (in_9.fill * _e4.y);
    float3 brighten_3 = ((max(in_9.metrics.y, 0.0) * max((_e4.x - _e4.y), 0.0))).xxx;
    return float4((ring_8.xyz + brighten_3), ring_8.w);
}

[numthreads(64, 1, 1)]
void pick_violin(uint local_index_4 : SV_GroupIndex, uint3 workgroup_id_4 : SV_GroupID, uint3 groups_4 : SV_GroupID)
{
    if (local_index_4 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_4 = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index_4);
    const uint _e3 = data_pick_group(workgroup_id_4, groups_4);
    const uint _e4 = data_pick_row(_e3, local_index_4);
    const DataPickCandidate _e5 = data_pick_invalid();
    best_4 = _e5;
    uint _e9 = category_params.count;
    if ((_e4 < _e9)) {
        const DataPickCandidate _e11 = violin_pick_row(_e4);
        DataPickCandidate _e12 = best_4;
        const bool _e13 = data_pick_better(_e11, _e12);
        if (_e13) {
            best_4 = _e11;
        }
    }
    DataPickCandidate _e14 = best_4;
    data_pick_store(local_index_4, _e3, _e14);
    return;
}

VertexOutput_vs_box_points vs_box_points(uint vi_10 : SV_VertexID, uint i_2 : SV_InstanceID)
{
    const BoxRawPoint _e2 = box_raw_point(i_2);
    const BarStyleSlot _e3 = box_points_slot();
    const BoxPointVsOut _e6 = box_point_vertex(vi_10, _e2, _e3.fill_color_premul, 0.0);
    const BoxPointVsOut boxpointvsout_2 = _e6;
    const VertexOutput_vs_box_points boxpointvsout_2_ = { boxpointvsout_2.local, boxpointvsout_2.marker, boxpointvsout_2.fill, boxpointvsout_2.metrics, boxpointvsout_2.pos };
    return boxpointvsout_2_;
}

float4 fs_box_points(FragmentInput_fs_box_points fragmentinput_fs_box_points) : SV_Target0
{
    BoxPointVsOut in_10 = { fragmentinput_fs_box_points.pos_21, fragmentinput_fs_box_points.local_215, fragmentinput_fs_box_points.marker_1, fragmentinput_fs_box_points.fill_18, fragmentinput_fs_box_points.metrics_17 };
    bool filled_5 = (in_10.metrics.x > 0.5);
    const float _e5 = box_point_distance(in_10);
    float aa_1 = fwidth(_e5);
    const float _e8 = marker_edge(_e5, filled_5);
    float alpha_1 = (1.0 - smoothstep(-(aa_1), aa_1, _e8));
    if ((alpha_1 <= 0.0)) {
        discard;
    }
    return (in_10.fill * alpha_1);
}

VertexOutput_vs_box_point_selection vs_box_point_selection(uint vi_11 : SV_VertexID, uint i_3 : SV_InstanceID)
{
    const BoxRawPoint _e2 = box_raw_point(i_3);
    float4 _e5 = style.color_premul;
    float _e8 = style.line_width_px;
    const BoxPointVsOut _e11 = box_point_vertex(vi_11, _e2, _e5, max(_e8, 0.0));
    const BoxPointVsOut boxpointvsout_3 = _e11;
    const VertexOutput_vs_box_point_selection boxpointvsout_3_ = { boxpointvsout_3.local, boxpointvsout_3.marker, boxpointvsout_3.fill, boxpointvsout_3.metrics, boxpointvsout_3.pos };
    return boxpointvsout_3_;
}

float4 fs_box_point_selection(FragmentInput_fs_box_point_selection fragmentinput_fs_box_point_selection) : SV_Target0
{
    BoxPointVsOut in_11 = { fragmentinput_fs_box_point_selection.pos_23, fragmentinput_fs_box_point_selection.local_217, fragmentinput_fs_box_point_selection.marker_3, fragmentinput_fs_box_point_selection.fill_20, fragmentinput_fs_box_point_selection.metrics_19 };
    const float _e1 = box_point_distance(in_11);
    float _e2 = fwidth(_e1);
    float aa_2 = max(_e2, 0.0001);
    float outer_6 = (1.0 - smoothstep(-(aa_2), aa_2, (_e1 - in_11.metrics.y)));
    float inner_3 = smoothstep(-(aa_2), aa_2, _e1);
    float alpha_2 = (outer_6 * inner_3);
    if ((alpha_2 <= 0.0)) {
        discard;
    }
    return (in_11.fill * alpha_2);
}

VertexOutput_vs_envelope_bars vs_envelope_bars(VsIn in_12)
{
    const ResolvedBarStyle _e1 = base_bar_style();
    const VsOut _e2 = bar_vertex(in_12, _e1);
    const VsOut vsout_5 = _e2;
    const VertexOutput_vs_envelope_bars vsout_5_ = { vsout_5.color_premul, vsout_5.pos };
    return vsout_5_;
}

VertexOutput_vs_envelope_mapped_bars vs_envelope_mapped_bars(VsIn in_13, uint inst_2 : SV_InstanceID)
{
    const ResolvedBarStyle _e2 = base_bar_style();
    const ResolvedBarStyle _e3 = resolve_bar_style(_e2, inst_2);
    const VsOut _e4 = bar_vertex(in_13, _e3);
    const VsOut vsout_6 = _e4;
    const VertexOutput_vs_envelope_mapped_bars vsout_6_ = { vsout_6.color_premul, vsout_6.pos };
    return vsout_6_;
}

float4 fs_main(FragmentInput_fs_main fragmentinput_fs_main) : SV_Target0
{
    VsOut in_14 = { fragmentinput_fs_main.pos_26, fragmentinput_fs_main.color_premul_2 };
    return in_14.color_premul;
}

[numthreads(64, 1, 1)]
void reduce_bar_envelope(uint3 gid : SV_DispatchThreadID)
{
    uint p = (uint)0;
    uint old = (uint)0;

    uint i_18 = (gid.x + ((gid.y * 65535u) * 64u));
    uint _e10 = envelope_params.count;
    if ((i_18 >= _e10)) {
        return;
    }
    uint _e15 = envelope_params.edges;
    float2 a_28 = asfloat(envelope_pool.Load2((_e15 + i_18)*8));
    uint _e22 = envelope_params.edges;
    float2 b_26 = asfloat(envelope_pool.Load2(((_e22 + i_18) + 1u)*8));
    uint _e31 = envelope_params.values;
    float2 value_6 = asfloat(envelope_pool.Load2((_e31 + i_18)*8));
    uint _e37 = style.shape_id;
    bool horizontal_22 = (_e37 == BAR_ORIENT_HORIZONTAL);
    const ResolvedBarStyle _e40 = base_bar_style();
    const ResolvedBarStyle _e41 = resolve_bar_style(_e40, i_18);
    uint _e45 = envelope_params.pixels;
    const uint2 _e47 = bar_envelope_columns(a_28, b_26, value_6, horizontal_22, _e41.width_ratio, float(_e45));
    p = _e47.x;
    uint2 loop_bound_35 = uint2(4294967295u, 4294967295u);
    bool loop_init_33 = true;
    while(true) {
        if (all(loop_bound_35 == uint2(0u, 0u))) { break; }
        loop_bound_35 -= uint2(loop_bound_35.y == 0u, 1u);
        if (!loop_init_33) {
            uint _e72 = p;
            p = (_e72 + 1u);
        }
        loop_init_33 = false;
        uint _e50 = p;
        if ((_e50 < _e47.y)) {
        } else {
            break;
        }
        {
            uint _e54 = p;
            uint _e56; envelope_atomic.InterlockedOr(_e54*4, 0, _e56);
            old = _e56;
            uint2 loop_bound_36 = uint2(4294967295u, 4294967295u);
            while(true) {
                if (all(loop_bound_36 == uint2(0u, 0u))) { break; }
                loop_bound_36 -= uint2(loop_bound_36.y == 0u, 1u);
                uint _e60 = old;
                const bool _e61 = envelope_better((i_18 + 1u), _e60);
                if (!(_e61)) {
                    break;
                }
                uint _e64 = p;
                uint _e66 = old;
                _atomic_compare_exchange_result_Uint_4_ _e69; envelope_atomic.InterlockedCompareExchange(_e64*4, _e66, (i_18 + 1u), _e69.old_value);
                _e69.exchanged = (_e69.old_value == _e66);
                if (_e69.exchanged) {
                    break;
                }
                old = _e69.old_value;
            }
        }
    }
    return;
}

[numthreads(64, 1, 1)]
void reduce_category_stacks(uint3 gid_1 : SV_DispatchThreadID)
{
    uint row_47 = (gid_1.x + ((gid_1.y * 65535u) * 64u));
    uint _e10 = category_params.count;
    if ((row_47 >= _e10)) {
        return;
    }
    uint _e14 = category_params.members;
    const CategoryStack _e15 = category_stack(row_47, _e14);
    float positive = (_e15.positive.x + _e15.positive.y);
    float negative = (_e15.negative.x + _e15.negative.y);
    const bool _e26 = bar_finite(positive);
    if (_e26) {
        const uint _e29 = data_pick_ordered_bits(positive);
        uint _e30; category_stack_extent.InterlockedMax(0, _e29, _e30);
    }
    const bool _e31 = bar_finite(negative);
    if (_e31) {
        const uint _e34 = data_pick_ordered_bits(negative);
        uint _e35; category_stack_extent.InterlockedMin(4, _e34, _e35);
        return;
    } else {
        return;
    }
}

VertexOutput_vs_bar_envelope vs_bar_envelope(uint vi_12 : SV_VertexID, uint p_1 : SV_InstanceID)
{
    EnvelopeVertex out_5 = (EnvelopeVertex)0;
    bool local_3 = (bool)0;
    uint corners[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    out_5.pos = float4(0.0, 0.0, 0.0, 1.0);
    uint winner = asuint(envelope_winners.Load(p_1*4));
    if ((winner == 0u)) {
        EnvelopeVertex _e14 = out_5;
        const EnvelopeVertex envelopevertex = _e14;
        const VertexOutput_vs_bar_envelope envelopevertex_1 = { envelopevertex.fill, envelopevertex.pos };
        return envelopevertex_1;
    }
    const ResolvedBarStyle _e15 = base_bar_style();
    const ResolvedBarStyle _e18 = resolve_bar_style(_e15, (winner - 1u));
    uint _e21 = style.shape_id;
    bool horizontal_23 = (_e21 == BAR_ORIENT_HORIZONTAL);
    uint _e27 = envelope_params.values;
    float2 _e32 = asfloat(envelope_pool.Load2(((_e27 + winner) - 1u)*8));
    const float2 _e33 = bar_baseline();
    const float2 _e34 = bar_envelope_magnitude(_e32, _e33, horizontal_23);
    float _e38 = transform.pixel_to_ndc.x;
    float _e42 = transform.pixel_to_ndc.y;
    float pixel_3 = (horizontal_23 ? _e42 : _e38);
    float low_3 = _e34.x;
    float high_2 = _e34.y;
    if ((_e18.border_width_px > 0.0)) {
        local_3 = (_e18.border_color_premul.w > 0.0);
    } else {
        local_3 = false;
    }
    bool border_2 = local_3;
    uint corner_7 = corners[min(uint(naga_mod(vi_12, 6u)), 5u)];
    float along_12 = (-1.0 + ((float(p_1) + (((corner_7 & 1u) != 0u) ? 1.0 : 0.0)) * pixel_3));
    float magnitude = ((corner_7 >= 2u) ? high_2 : low_3);
    out_5.pos = float4((horizontal_23 ? float2(magnitude, along_12) : float2(along_12, magnitude)), 0.0, 1.0);
    out_5.fill = (border_2 ? _e18.border_color_premul : _e18.fill_color_premul);
    EnvelopeVertex _e95 = out_5;
    const EnvelopeVertex envelopevertex_2 = _e95;
    const VertexOutput_vs_bar_envelope envelopevertex_2_ = { envelopevertex_2.fill, envelopevertex_2.pos };
    return envelopevertex_2_;
}

float4 fs_bar_envelope(FragmentInput_fs_bar_envelope fragmentinput_fs_bar_envelope) : SV_Target0
{
    EnvelopeVertex in_15 = { fragmentinput_fs_bar_envelope.pos_28, fragmentinput_fs_bar_envelope.fill_22 };
    return in_15.fill;
}

[numthreads(64, 1, 1)]
void pick_histogram_bin(uint local_index_5 : SV_GroupIndex, uint3 workgroup_id_5 : SV_GroupID, uint3 groups_5 : SV_GroupID)
{
    if (local_index_5 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_5 = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index_5);
    const uint _e3 = data_pick_group(workgroup_id_5, groups_5);
    const uint _e4 = data_pick_row(_e3, local_index_5);
    const DataPickCandidate _e5 = data_pick_invalid();
    best_5 = _e5;
    uint _e10 = data_pick_query.data.z;
    if ((_e4 < _e10)) {
        const DataPickCandidate _e12 = data_pick_bar(_e4);
        DataPickCandidate _e13 = best_5;
        const bool _e14 = data_pick_better(_e12, _e13);
        if (_e14) {
            best_5 = _e12;
        }
    }
    DataPickCandidate _e15 = best_5;
    data_pick_store(local_index_5, _e3, _e15);
    return;
}

uint NagaBufferLengthRW(RWByteAddressBuffer buffer)
{
    uint ret;
    buffer.GetDimensions(ret);
    return ret;
}

[numthreads(64, 1, 1)]
void pick_reduce_data(uint local_index_6 : SV_GroupIndex)
{
    if (local_index_6 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_6 = (DataPickCandidate)0;
    uint index = (uint)0;

    figgy_zero_workgroup(local_index_6);
    const DataPickCandidate _e1 = data_pick_invalid();
    best_6 = _e1;
    uint count = ((NagaBufferLengthRW(data_pick_partials) - 0) / 32);
    index = local_index_6;
    uint2 loop_bound_37 = uint2(4294967295u, 4294967295u);
    while(true) {
        if (all(loop_bound_37 == uint2(0u, 0u))) { break; }
        loop_bound_37 -= uint2(loop_bound_37.y == 0u, 1u);
        uint _e6 = index;
        if ((_e6 < count)) {
        } else {
            break;
        }
        {
            uint _e9 = index;
            DataPickCandidate candidate_3 = ConstructDataPickCandidate(asuint(data_pick_partials.Load(_e9*32+0)), asuint(data_pick_partials.Load(_e9*32+4)), asuint(data_pick_partials.Load(_e9*32+8)), asuint(data_pick_partials.Load(_e9*32+12)), asuint(data_pick_partials.Load(_e9*32+16)), asuint(data_pick_partials.Load(_e9*32+20)), asfloat(data_pick_partials.Load(_e9*32+24)), asuint(data_pick_partials.Load(_e9*32+28)));
            DataPickCandidate _e12 = best_6;
            const bool _e13 = data_pick_better(candidate_3, _e12);
            if (_e13) {
                best_6 = candidate_3;
            }
            uint _e14 = index;
            index = (_e14 + DATA_PICK_WORKGROUP_SIZE);
        }
    }
    DataPickCandidate _e17 = best_6;
    const DataPickCandidate _e18 = data_pick_fold(local_index_6, _e17);
    if ((local_index_6 == 0u)) {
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

VertexOutput_vs_bar_selection vs_bar_selection(VsIn in_16)
{
    const ResolvedBarStyle _e1 = base_bar_style();
    const VsOut _e2 = bar_selection_vertex(in_16, _e1);
    const VsOut vsout_7 = _e2;
    const VertexOutput_vs_bar_selection vsout_7_ = { vsout_7.color_premul, vsout_7.pos };
    return vsout_7_;
}

VertexOutput_vs_bar_selection_mapped vs_bar_selection_mapped(VsIn in_17)
{
    const ResolvedBarStyle _e1 = base_bar_style();
    uint _e4 = style.dash_len;
    const ResolvedBarStyle _e5 = resolve_bar_style(_e1, _e4);
    const VsOut _e6 = bar_selection_vertex(in_17, _e5);
    const VsOut vsout_8 = _e6;
    const VertexOutput_vs_bar_selection_mapped vsout_8_ = { vsout_8.color_premul, vsout_8.pos };
    return vsout_8_;
}

ContourLabelFrame ConstructContourLabelFrame(float2 arg0, float2 arg1, float2 arg2) {
    ContourLabelFrame ret = (ContourLabelFrame)0;
    ret.centre = arg0;
    ret.right = arg1;
    ret.up = arg2;
    return ret;
}

VertexOutput_vs_value_label vs_value_label(uint vid : SV_VertexID, uint row_6 : SV_InstanceID)
{
    ValueLabelOut out_6 = (ValueLabelOut)0;
    LabelOut quad = (LabelOut)0;
    bool local_4 = (bool)0;

    const ValueLabelBox _e3 = value_label_place(row_6);
    const LabelOut _e4 = label_quad_hidden();
    quad = _e4;
    if (_e3.valid) {
        float2 size_19 = (_e3.rect.zw - _e3.rect.xy);
        const float2 _e19 = value_label_ndc(((_e3.rect.xy + _e3.rect.zw) * 0.5));
        ContourLabelFrame frame_5 = ConstructContourLabelFrame(_e19, float2(1.0, 0.0), float2(0.0, 1.0));
        Transform _e28 = transform;
        LabelParams _e31 = value_label.atlas;
        const LabelOut _e34 = label_quad(_e28, _e31, vid, frame_5, row_6, size_19.x, true);
        quad = _e34;
    }
    float4 _e37 = quad.pos;
    out_6.pos = _e37;
    float2 _e40 = quad.uv;
    out_6.uv = _e40;
    float4 _e42 = quad.pos;
    float _e46 = quad.pos.w;
    float2 ndc_2 = (_e42.xy / (max(_e46, 1e-6)).xx);
    float _e58 = transform.pixel_to_ndc.x;
    float _e66 = transform.pixel_to_ndc.y;
    out_6.local = float2(((ndc_2.x + 1.0) / _e58), ((1.0 - ndc_2.y) / _e66));
    float4 _e72 = value_label.ink_back;
    out_6.under = _e72;
    out_6.split = (0.0).xxxx;
    out_6.bar = float4(1.0, 1.0, 0.0, 0.0);
    if (_e3.valid) {
        const bool _e85 = value_label_contrast();
        local_4 = _e85;
    } else {
        local_4 = false;
    }
    bool _e87 = local_4;
    if (_e87) {
        value_label_under(row_6, out_6);
    }
    ValueLabelOut _e88 = out_6;
    const ValueLabelOut valuelabelout = _e88;
    const VertexOutput_vs_value_label valuelabelout_1 = { valuelabelout.uv, valuelabelout.local, valuelabelout.under, valuelabelout.split, valuelabelout.bar, valuelabelout.pos };
    return valuelabelout_1;
}

float4 fs_value_label(FragmentInput_fs_value_label fragmentinput_fs_value_label) : SV_Target0
{
    ValueLabelOut in_18 = { fragmentinput_fs_value_label.pos_32, fragmentinput_fs_value_label.uv_1, fragmentinput_fs_value_label.local_219, fragmentinput_fs_value_label.under_3, fragmentinput_fs_value_label.split_3, fragmentinput_fs_value_label.bar_16 };
    bool local_5 = (bool)0;
    float3 under = (float3)0;
    bool local_6 = (bool)0;

    float4 texel = value_label_atlas.SampleLevel(value_label_sampler, in_18.uv, 0.0);
    const bool _e6 = value_label_contrast();
    if (!(_e6)) {
        return texel;
    }
    if (all((in_18.local >= in_18.bar.xy))) {
        local_5 = all((in_18.local <= in_18.bar.zw));
    } else {
        local_5 = false;
    }
    bool on_bar = local_5;
    float4 _e24 = value_label.ink_back;
    under = (on_bar ? in_18.under.xyz : _e24.xyz);
    if (on_bar) {
        local_6 = (in_18.split.y != 0.0);
    } else {
        local_6 = false;
    }
    bool _e37 = local_6;
    if (_e37) {
        float along_13 = ((in_18.split.w > 0.5) ? in_18.local.x : in_18.local.y);
        if ((((along_13 - in_18.split.x) * in_18.split.y) > 0.0)) {
            float4 _e57 = value_label.ink_back;
            float3 _e59 = under;
            under = lerp(_e57.xyz, _e59, in_18.split.z);
        }
    }
    float3 _e63 = under;
    const float3 _e64 = value_label_ink(_e63);
    return float4((_e64 * texel.w), texel.w);
}

VertexOutput_vs_value_label_selection vs_value_label_selection(uint vi_13 : SV_VertexID, uint row_7 : SV_InstanceID)
{
    ValueLabelSelectionOut out_7 = (ValueLabelSelectionOut)0;
    uint corner_map[6] = Constructarray6_uint_(0u, 1u, 2u, 2u, 1u, 3u);

    out_7.pos = float4(0.0, 0.0, 0.0, 1.0);
    out_7.local = (0.0).xx;
    out_7.rect = (0.0).xxxx;
    const ValueLabelBox _e15 = value_label_place(row_7);
    if (!(_e15.valid)) {
        ValueLabelSelectionOut _e18 = out_7;
        const ValueLabelSelectionOut valuelabelselectionout = _e18;
        const VertexOutput_vs_value_label_selection valuelabelselectionout_1 = { valuelabelselectionout.local, valuelabelselectionout.rect, valuelabelselectionout.pos };
        return valuelabelselectionout_1;
    }
    const float4 _e19 = value_label_selection_rect(_e15);
    out_7.rect = _e19;
    float _e24 = value_label.selection.x;
    float reach_4 = ((_e24 * 0.5) + 1.0);
    uint corner_8 = corner_map[min(uint(naga_mod(vi_13, 6u)), 5u)];
    float2 lo_13 = (_e19.xy - (reach_4).xx);
    float2 hi_13 = (_e19.zw + (reach_4).xx);
    float2 p_46 = float2((((corner_8 & 1u) != 0u) ? hi_13.x : lo_13.x), ((corner_8 >= 2u) ? hi_13.y : lo_13.y));
    out_7.local = p_46;
    const float2 _e62 = value_label_ndc(p_46);
    out_7.pos = float4(_e62, 0.0, 1.0);
    ValueLabelSelectionOut _e66 = out_7;
    const ValueLabelSelectionOut valuelabelselectionout_2 = _e66;
    const VertexOutput_vs_value_label_selection valuelabelselectionout_2_ = { valuelabelselectionout_2.local, valuelabelselectionout_2.rect, valuelabelselectionout_2.pos };
    return valuelabelselectionout_2_;
}

float4 fs_value_label_selection(FragmentInput_fs_value_label_selection fragmentinput_fs_value_label_selection) : SV_Target0
{
    ValueLabelSelectionOut in_19 = { fragmentinput_fs_value_label_selection.pos_34, fragmentinput_fs_value_label_selection.local_221, fragmentinput_fs_value_label_selection.rect_18 };
    const float _e3 = value_label_rect_distance(in_19.local, in_19.rect);
    float d_14 = abs(_e3);
    float _e8 = value_label.selection.x;
    float coverage_2 = clamp((((_e8 * 0.5) - d_14) + 0.5), 0.0, 1.0);
    if ((coverage_2 <= 0.0)) {
        discard;
    }
    float4 _e21 = value_label.selection_color;
    return (_e21 * coverage_2);
}

[numthreads(64, 1, 1)]
void pick_value_labels(uint local_index_7 : SV_GroupIndex, uint3 workgroup_id_6 : SV_GroupID, uint3 groups_6 : SV_GroupID)
{
    if (local_index_7 == 0) {
        data_pick_shared = (DataPickCandidate[64])0;
    }
    GroupMemoryBarrierWithGroupSync();
    DataPickCandidate best_7 = (DataPickCandidate)0;

    figgy_zero_workgroup(local_index_7);
    const uint _e3 = data_pick_group(workgroup_id_6, groups_6);
    const uint _e4 = data_pick_row(_e3, local_index_7);
    const DataPickCandidate _e5 = data_pick_invalid();
    best_7 = _e5;
    uint _e10 = value_label.shape.y;
    if ((_e4 < _e10)) {
        const DataPickCandidate _e12 = value_label_pick(_e4);
        DataPickCandidate _e13 = best_7;
        const bool _e14 = data_pick_better(_e12, _e13);
        if (_e14) {
            best_7 = _e12;
        }
    }
    DataPickCandidate _e15 = best_7;
    data_pick_store(local_index_7, _e3, _e15);
    return;
}
