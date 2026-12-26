// The elements of a molecule (#560): the colour and the radius an atom
// takes from its atomic number. Shared by the impostor modules and the
// bond pick (`gpu_pick/nearest_project_bond_3d.wgsl`), so a bond is picked
// outside the balls the draw places at its ends.

/// The conventional colour (rgb) and van der Waals radius in ångström (a)
/// of an element: CPK colours as Jmol draws them, Bondi radii; any other
/// element is pink with a carbon's radius.
fn molecule_element_look(element: u32) -> vec4<f32> {
    switch element {
        case 1u: { return vec4<f32>(1.0, 1.0, 1.0, 1.20); }
        case 2u: { return vec4<f32>(0.851, 1.0, 1.0, 1.40); }
        case 6u: { return vec4<f32>(0.565, 0.565, 0.565, 1.70); }
        case 7u: { return vec4<f32>(0.188, 0.314, 0.973, 1.55); }
        case 8u: { return vec4<f32>(1.0, 0.051, 0.051, 1.52); }
        case 9u: { return vec4<f32>(0.565, 0.878, 0.314, 1.47); }
        case 11u: { return vec4<f32>(0.671, 0.361, 0.949, 2.27); }
        case 12u: { return vec4<f32>(0.541, 1.0, 0.0, 1.73); }
        case 15u: { return vec4<f32>(1.0, 0.502, 0.0, 1.80); }
        case 16u: { return vec4<f32>(1.0, 1.0, 0.188, 1.80); }
        case 17u: { return vec4<f32>(0.122, 0.941, 0.122, 1.75); }
        case 19u: { return vec4<f32>(0.561, 0.251, 0.831, 2.75); }
        case 20u: { return vec4<f32>(0.239, 1.0, 0.0, 2.31); }
        case 26u: { return vec4<f32>(0.878, 0.4, 0.2, 2.00); }
        case 29u: { return vec4<f32>(0.784, 0.502, 0.2, 1.40); }
        case 30u: { return vec4<f32>(0.49, 0.502, 0.69, 1.39); }
        case 35u: { return vec4<f32>(0.651, 0.161, 0.161, 1.85); }
        case 53u: { return vec4<f32>(0.58, 0.0, 0.58, 1.98); }
        default: { return vec4<f32>(1.0, 0.078, 0.576, 1.70); }
    }
}
