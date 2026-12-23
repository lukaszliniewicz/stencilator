//! Everyday names for colours, such as "Navy" or "Light green".

use std::cmp::Ordering;

use crate::colour::{Rgb, linear};

/// How much more a difference in hue or strength counts than one in lightness, so that a
/// dark red is a red before it is a dark brown.
const CHROMA_WEIGHT: f64 = 1.8;

/// The everyday name closest to `colour`.
///
/// Distances are in OKLab, where pure blue lies among the blues; in CIELAB it is nearest
/// to violet.
pub(crate) fn plain(colour: Rgb) -> &'static str {
    let [l, a, b] = oklab(colour);
    let distance = |hex: u32| {
        let [_, red, green, blue] = hex.to_be_bytes();
        let [other_l, other_a, other_b] = oklab([red, green, blue]);
        let [dl, da, db] = [l - other_l, CHROMA_WEIGHT * (a - other_a), CHROMA_WEIGHT * (b - other_b)];
        dl * dl + da * da + db * db
    };
    let nearest = NAMES.iter().map(|&(name, hex)| (name, distance(hex)));
    nearest.min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal)).map_or("", |(name, _)| name)
}

/// Björn Ottosson's OKLab.
fn oklab(colour: Rgb) -> [f64; 3] {
    let [red, green, blue] = colour.map(linear);
    let [long, medium, short] = [
        0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_992_9 * blue,
        0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue,
        0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue,
    ]
    .map(libm::cbrt);
    [
        0.210_454_255_3 * long + 0.793_617_785_0 * medium - 0.004_072_046_8 * short,
        1.977_998_495_1 * long - 2.428_592_205_0 * medium + 0.450_593_709_9 * short,
        0.025_904_037_1 * long + 0.782_771_766_2 * medium - 0.808_675_766_0 * short,
    ]
}

// Mostly from the xkcd colour survey (https://xkcd.com/color/rgb/, public domain), less the
// names few would call out across a workshop, with a second or third example where one is
// too far from other colours people call by that name.
#[rustfmt::skip]
const NAMES: [(&str, u32); 121] = [
    ("Black", 0x00_00_00), ("Black", 0x14_14_14), ("Charcoal", 0x33_35_36), ("Dark grey", 0x55_55_55),
    ("Grey", 0x87_87_87), ("Light grey", 0xc4_c6_c4), ("Light grey", 0xe4_e4_e4), ("White", 0xff_ff_ff),
    ("Off white", 0xf6_f3_e8), ("Cream", 0xff_ff_c2), ("Cream", 0xff_f0_cf), ("Beige", 0xe6_da_a6),
    ("Beige", 0xe4_d3_b4), ("Tan", 0xd1_b2_6f), ("Tan", 0xc8_a6_78), ("Sand", 0xe2_ca_76), ("Brown", 0x65_37_00),
    ("Brown", 0x7b_4a_26), ("Dark brown", 0x34_1c_02), ("Dark brown", 0x4a_2a_18), ("Light brown", 0xad_81_50),
    ("Rust", 0xa8_3c_09), ("Terracotta", 0xca_66_41), ("Maroon", 0x65_00_21), ("Maroon", 0x5a_0f_14),
    ("Dark red", 0x84_00_00), ("Dark red", 0x93_1a_1c), ("Red", 0xe5_00_00), ("Red", 0xff_00_00), ("Red", 0xc6_28_28),
    ("Crimson", 0xbe_01_19), ("Coral", 0xfc_5a_50), ("Coral", 0xff_7f_50), ("Coral", 0xe7_6f_51),
    ("Salmon", 0xff_79_6c), ("Salmon", 0xfa_9a_85), ("Peach", 0xff_b0_7c), ("Peach", 0xff_cb_a4),
    ("Orange", 0xf9_73_06), ("Orange", 0xff_8c_1a), ("Dark orange", 0xc6_51_02), ("Amber", 0xfe_b3_08),
    ("Gold", 0xdb_b4_0c), ("Gold", 0xff_d7_00), ("Mustard", 0xce_b3_01), ("Mustard", 0xc9_a2_27),
    ("Ochre", 0xbf_90_05), ("Yellow", 0xff_ff_14), ("Yellow", 0xff_e5_28), ("Pale yellow", 0xff_ff_84),
    ("Lime green", 0x89_fe_05), ("Lime green", 0x00_ff_00), ("Yellow green", 0xc0_fb_2d),
    ("Yellow green", 0xa4_c6_39), ("Olive", 0x6e_75_0e), ("Olive", 0x80_80_00), ("Dark olive", 0x37_3e_02),
    ("Light green", 0x96_f9_7b), ("Light green", 0x90_d8_90), ("Pale green", 0xc7_fd_b5), ("Pale green", 0xd8_f0_d8),
    ("Green", 0x15_b0_1a), ("Green", 0x2e_8b_2e), ("Dark green", 0x03_35_00), ("Dark green", 0x14_50_1e),
    ("Sage", 0x87_ae_73), ("Sage", 0x9c_af_88), ("Moss green", 0x65_8b_38), ("Mint", 0x9f_fe_b0),
    ("Mint", 0xa8_e6_c8), ("Teal", 0x02_93_86), ("Teal", 0x00_78_78), ("Dark teal", 0x01_4d_4e),
    ("Turquoise", 0x06_c2_ac), ("Turquoise", 0x40_c8_c0), ("Aqua", 0x13_ea_c9), ("Cyan", 0x00_ff_ff),
    ("Light blue", 0x95_d0_fc), ("Light blue", 0xad_d8_f0), ("Sky blue", 0x75_bb_fd), ("Sky blue", 0x40_b4_f0),
    ("Pale blue", 0xd0_fe_fe), ("Pale blue", 0xd4_ea_f7), ("Blue", 0x03_43_df), ("Blue", 0x00_00_ff),
    ("Blue", 0x1f_5f_bf), ("Bright blue", 0x01_65_fc), ("Royal blue", 0x05_04_aa), ("Royal blue", 0x2a_3f_a8),
    ("Navy", 0x01_15_3e), ("Navy", 0x00_00_80), ("Navy", 0x1d_2f_5c), ("Denim", 0x3b_63_8c),
    ("Steel blue", 0x5a_7d_9a), ("Blue grey", 0x60_7c_8e), ("Blue grey", 0x8a_97_ad), ("Indigo", 0x38_02_82),
    ("Indigo", 0x4b_2a_9a), ("Violet", 0x9a_0e_ea), ("Violet", 0x7f_3f_df), ("Purple", 0x7e_1e_9c),
    ("Purple", 0x80_00_80), ("Dark purple", 0x35_06_3e), ("Light purple", 0xbf_77_f6), ("Light purple", 0xa7_7b_ca),
    ("Lavender", 0xc7_9f_ef), ("Lavender", 0xd8_c8_f0), ("Lavender", 0xe6_e6_fa), ("Mauve", 0xae_71_81),
    ("Mauve", 0xa9_8b_a8), ("Plum", 0x58_0f_41), ("Magenta", 0xc2_00_78), ("Magenta", 0xff_00_ff),
    ("Hot pink", 0xff_02_8d), ("Pink", 0xff_81_c0), ("Pink", 0xf4_8f_b1), ("Light pink", 0xff_d1_df),
    ("Dusty pink", 0xd5_8a_94), ("Dark pink", 0xcb_41_6b), ("Taupe", 0x8b_7b_6b), ("Taupe", 0xb9_a2_81),
];

#[cfg(test)]
pub(crate) fn all() -> impl Iterator<Item = &'static str> {
    NAMES.iter().map(|&(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_get_the_names_people_use() {
        for (colour, name) in [
            ([0, 0, 0], "Black"),
            ([255, 255, 255], "White"),
            ([128, 128, 128], "Grey"),
            ([255, 0, 0], "Red"),
            ([0, 0, 255], "Blue"),
            ([0, 0, 128], "Navy"),
            ([29, 47, 92], "Navy"),
            ([239, 125, 45], "Orange"),
            ([255, 215, 0], "Gold"),
            ([255, 192, 203], "Light pink"),
            ([139, 90, 43], "Brown"),
            ([135, 206, 235], "Light blue"),
            ([46, 125, 50], "Green"),
            ([64, 224, 208], "Aqua"),
        ] {
            assert_eq!(plain(colour), name, "{colour:?}");
        }
    }
}
