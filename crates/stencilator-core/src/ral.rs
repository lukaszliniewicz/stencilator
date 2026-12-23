//! Names and approximate screen colours for RAL Classic. See the third-party notices in LICENSE.

use serde::Serialize;

use crate::colour::{Rgb, srgb_to_lab};

/// A nearest RAL Classic code and its approximate sRGB swatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Match {
    /// The four-digit RAL code.
    pub code: u16,
    /// Its English name.
    pub name: &'static str,
    /// An unofficial sRGB approximation.
    #[serde(serialize_with = "crate::colour::hex")]
    pub colour: Rgb,
}

pub(crate) fn nearest(colour: Rgb) -> Match {
    let lab = srgb_to_lab(colour);
    let mut best = Match { code: 1000, name: "Green beige", colour: [0xcd, 0xba, 0x88] };
    let mut distance = f64::INFINITY;
    for (code, hex, name) in CLASSIC {
        let [_, red, green, blue] = hex.to_be_bytes();
        let colour = [red, green, blue];
        let [l, a, b] = srgb_to_lab(colour);
        let [dl, da, db] = [l - lab[0], a - lab[1], b - lab[2]];
        let squared = dl * dl + da * da + db * db;
        if squared < distance {
            best = Match { code, name, colour };
            distance = squared;
        }
    }
    best
}

// Codes and sRGB values from Chromonym 3.18.2, originally from ral-color-converter;
// English names from https://en.wikipedia.org/wiki/List_of_RAL_colours.
#[rustfmt::skip]
const CLASSIC: [(u16, u32, &str); 216] = [
    (1000, 0xcd_ba_88, "Green beige"), (1001, 0xd0_b0_84, "Beige"), (1002, 0xd2_aa_6d, "Sand yellow"),
    (1003, 0xf9_a9_00, "Signal yellow"), (1004, 0xe4_9e_00, "Golden yellow"), (1005, 0xcb_8f_00, "Honey yellow"),
    (1006, 0xe1_90_00, "Maize yellow"), (1007, 0xe8_8c_00, "Daffodil yellow"), (1011, 0xaf_80_50, "Brown beige"),
    (1012, 0xdd_af_28, "Lemon yellow"), (1013, 0xe3_d9_c7, "Oyster white"), (1014, 0xdd_c4_9b, "Ivory"),
    (1015, 0xe6_d2_b5, "Light ivory"), (1016, 0xf1_dd_39, "Sulfur yellow"), (1017, 0xf6_a9_51, "Saffron yellow"),
    (1018, 0xfa_ca_31, "Zinc yellow"), (1019, 0xa4_8f_7a, "Grey beige"), (1020, 0xa0_8f_65, "Olive yellow"),
    (1021, 0xf6_b6_00, "Colza yellow"), (1023, 0xf7_b5_00, "Traffic yellow"), (1024, 0xba_8f_4c, "Ochre yellow"),
    (1026, 0xff_ff_00, "Luminous yellow"), (1027, 0xa7_7f_0f, "Curry"), (1028, 0xff_9c_00, "Melon yellow"),
    (1032, 0xe2_a3_00, "Broom yellow"), (1033, 0xf9_9a_1d, "Dahlia yellow"), (1034, 0xeb_9c_52, "Pastel yellow"),
    (1035, 0x8f_83_70, "Pearl beige"), (1036, 0x80_64_40, "Pearl gold"), (1037, 0xf0_92_00, "Sun yellow"),
    (2000, 0xda_6e_00, "Yellow orange"), (2001, 0xba_48_1c, "Red orange"), (2002, 0xbf_39_22, "Vermilion"),
    (2003, 0xf6_78_29, "Pastel orange"), (2004, 0xe2_53_04, "Pure orange"), (2005, 0xff_4d_08, "Luminous orange"),
    (2007, 0xff_b2_00, "Luminous bright orange"), (2008, 0xec_6b_22, "Bright red orange"),
    (2009, 0xde_53_08, "Traffic orange"), (2010, 0xd0_5d_29, "Signal orange"), (2011, 0xe2_6e_0f, "Deep orange"),
    (2012, 0xd5_65_4e, "Salmon orange"), (2013, 0x92_3e_25, "Pearl orange"), (2017, 0xfc_55_00, "RAL orange"),
    (3000, 0xa7_29_20, "Flame red"), (3001, 0x9b_24_23, "Signal red"), (3002, 0x9b_23_21, "Carmine red"),
    (3003, 0x86_1a_22, "Ruby red"), (3004, 0x6b_1c_23, "Purple red"), (3005, 0x59_19_1f, "Wine red"),
    (3007, 0x3e_20_22, "Black red"), (3009, 0x6d_34_2d, "Oxide red"), (3011, 0x78_24_23, "Brown red"),
    (3012, 0xc5_85_6d, "Beige red"), (3013, 0x97_2e_25, "Tomato red"), (3014, 0xcb_73_75, "Antique pink"),
    (3015, 0xd8_a0_a6, "Light pink"), (3016, 0xa6_3d_30, "Coral red"), (3017, 0xca_55_5d, "Rose"),
    (3018, 0xc6_3f_4a, "Strawberry red"), (3020, 0xbb_1f_11, "Traffic red"), (3022, 0xcf_69_55, "Salmon pink"),
    (3024, 0xff_2d_21, "Luminous red"), (3026, 0xff_2a_1c, "Luminous bright red"),
    (3027, 0xab_27_3c, "Raspberry red"), (3028, 0xcc_2c_24, "Pure red"), (3031, 0xa6_34_37, "Orient red"),
    (3032, 0x70_1d_24, "Pearl ruby red"), (3033, 0xa5_3a_2e, "Pearl pink"), (4001, 0x81_61_83, "Red lilac"),
    (4002, 0x8d_3c_4b, "Red violet"), (4003, 0xc4_61_8c, "Heather violet"), (4004, 0x65_1e_38, "Claret violet"),
    (4005, 0x76_68_9a, "Blue lilac"), (4006, 0x90_33_73, "Traffic purple"), (4007, 0x47_24_3c, "Purple violet"),
    (4008, 0x84_4c_82, "Signal violet"), (4009, 0x9d_86_92, "Pastel violet"), (4010, 0xbb_40_77, "Telemagenta"),
    (4011, 0x6e_63_87, "Pearl violet"), (4012, 0x6a_6b_7f, "Pearl blackberry"), (5000, 0x30_4f_6e, "Violet blue"),
    (5001, 0x000e_4c64, "Green blue"), (5002, 0x00_38_7a, "Ultramarine blue"), (5003, 0x1f_38_55, "Sapphire blue"),
    (5004, 0x19_1e_28, "Black blue"), (5005, 0x00_53_87, "Signal blue"), (5007, 0x37_6b_8c, "Brilliant blue"),
    (5008, 0x2b_3a_44, "Grey blue"), (5009, 0x21_5f_78, "Azure blue"), (5010, 0x00_4f_7c, "Gentian blue"),
    (5011, 0x1a_2b_3c, "Steel blue"), (5012, 0x00_89_b6, "Light blue"), (5013, 0x19_31_53, "Cobalt blue"),
    (5014, 0x63_7d_96, "Pigeon blue"), (5015, 0x00_7c_af, "Sky blue"), (5017, 0x00_5b_8c, "Traffic blue"),
    (5018, 0x04_8b_8c, "Turquoise blue"), (5019, 0x00_5e_83, "Capri blue"), (5020, 0x00_41_4b, "Ocean blue"),
    (5021, 0x00_75_77, "Water blue"), (5022, 0x22_2d_5a, "Night blue"), (5023, 0x41_69_8c, "Distant blue"),
    (5024, 0x60_93_ac, "Pastel blue"), (5025, 0x20_69_7c, "Pearl gentian blue"),
    (5026, 0x0f_30_52, "Pearl night blue"), (6000, 0x3c_74_60, "Patina green"), (6001, 0x36_67_35, "Emerald green"),
    (6002, 0x32_59_28, "Leaf green"), (6003, 0x50_53_3c, "Olive green"), (6004, 0x02_44_42, "Blue green"),
    (6005, 0x0011_4232, "Moss green"), (6006, 0x3c_39_2e, "Grey olive"), (6007, 0x2c_32_22, "Bottle green"),
    (6008, 0x36_34_2a, "Brown green"), (6009, 0x27_35_2a, "Fir green"), (6010, 0x4d_6f_39, "Grass green"),
    (6011, 0x6b_7c_59, "Reseda green"), (6012, 0x2f_3d_3a, "Black green"), (6013, 0x7c_76_5a, "Reed green"),
    (6014, 0x47_41_35, "Yellow olive"), (6015, 0x3d_3d_36, "Black olive"), (6016, 0x00_69_4c, "Turquoise green"),
    (6017, 0x58_7f_40, "May green"), (6018, 0x60_99_3b, "Yellow green"), (6019, 0xb9_ce_ac, "Pastel green"),
    (6020, 0x37_42_2f, "Chrome green"), (6021, 0x8a_99_77, "Pale green"), (6022, 0x3a_33_27, "Brown olive"),
    (6024, 0x00_83_51, "Traffic green"), (6025, 0x5e_6e_3b, "Fern green"), (6026, 0x00_5f_4e, "Opal green"),
    (6027, 0x7e_ba_b5, "Light green"), (6028, 0x31_54_42, "Pine green"), (6029, 0x00_6f_3d, "Mint green"),
    (6032, 0x23_7f_52, "Signal green"), (6033, 0x45_87_7f, "Mint turquoise"), (6034, 0x7a_ad_ac, "Pastel turquoise"),
    (6035, 0x19_4d_25, "Pearl green"), (6036, 0x04_57_4b, "Pearl opal green"), (6037, 0x00_8b_29, "Pure green"),
    (6038, 0x00_b5_1b, "Luminous green"), (6039, 0xb3_c4_3e, "Fibrous green"), (7000, 0x7a_88_8e, "Squirrel grey"),
    (7001, 0x8c_97_9c, "Silver grey"), (7002, 0x81_78_63, "Olive grey"), (7003, 0x79_76_69, "Moss grey"),
    (7004, 0x9a_9b_9b, "Signal grey"), (7005, 0x6b_6e_6b, "Mouse grey"), (7006, 0x76_6a_5e, "Beige grey"),
    (7008, 0x74_5f_3d, "Khaki grey"), (7009, 0x5d_60_58, "Green grey"), (7010, 0x58_5c_56, "Tarpaulin grey"),
    (7011, 0x52_59_5d, "Iron grey"), (7012, 0x57_5d_5e, "Basalt grey"), (7013, 0x57_50_44, "Brown grey"),
    (7015, 0x4f_53_58, "Slate grey"), (7016, 0x38_3e_42, "Anthracite grey"), (7021, 0x2f_32_34, "Black grey"),
    (7022, 0x4c_4a_44, "Umbra grey"), (7023, 0x80_80_76, "Concrete grey"), (7024, 0x45_49_4e, "Graphite grey"),
    (7026, 0x37_43_45, "Granite grey"), (7030, 0x92_8e_85, "Stone grey"), (7031, 0x5b_68_6d, "Blue grey"),
    (7032, 0xb5_b0_a1, "Pebble grey"), (7033, 0x7f_82_74, "Cement grey"), (7034, 0x92_88_6f, "Yellow grey"),
    (7035, 0xc5_c7_c4, "Light grey"), (7036, 0x97_93_92, "Platinum grey"), (7037, 0x7a_7b_7a, "Dusty grey"),
    (7038, 0xb0_b0_a9, "Agate grey"), (7039, 0x6b_66_5e, "Quartz grey"), (7040, 0x98_9e_a1, "Window grey"),
    (7042, 0x8e_92_91, "Traffic grey A"), (7043, 0x4f_52_50, "Traffic grey B"), (7044, 0xb7_b3_a8, "Silk grey"),
    (7045, 0x8d_92_95, "Telegrey 1"), (7046, 0x7e_86_8a, "Telegrey 2"), (7047, 0xc8_c8_c7, "Telegrey 4"),
    (7048, 0x81_7b_73, "Pearl mouse grey"), (8000, 0x89_69_3f, "Green brown"), (8001, 0x9d_62_2b, "Ochre brown"),
    (8002, 0x79_4d_3e, "Signal brown"), (8003, 0x7e_4b_27, "Clay brown"), (8004, 0x8d_49_31, "Copper brown"),
    (8007, 0x70_46_2b, "Fawn brown"), (8008, 0x72_4a_25, "Olive brown"), (8011, 0x5a_38_27, "Nut brown"),
    (8012, 0x66_33_2b, "Red brown"), (8014, 0x4a_35_26, "Sepia brown"), (8015, 0x5e_2f_26, "Chestnut brown"),
    (8016, 0x4c_2b_20, "Mahogany brown"), (8017, 0x44_2f_29, "Chocolate brown"), (8019, 0x3d_36_35, "Grey brown"),
    (8022, 0x1a_17_19, "Black brown"), (8023, 0xa4_57_29, "Orange brown"), (8024, 0x79_50_38, "Beige brown"),
    (8025, 0x75_58_47, "Pale brown"), (8028, 0x51_3a_2a, "Terra brown"), (8029, 0x7f_40_31, "Pearl copper"),
    (9001, 0xe9_e0_d2, "Cream"), (9002, 0xd6_d5_cb, "Grey white"), (9003, 0xec_ec_e7, "Signal white"),
    (9004, 0x2b_2b_2c, "Signal black"), (9005, 0x0e_0e_10, "Jet black"), (9006, 0xa1_a1_a0, "White aluminium"),
    (9007, 0x86_85_81, "Grey aluminium"), (9010, 0xf1_ed_e1, "Pure white"), (9011, 0x27_29_2b, "Graphite black"),
    (9012, 0xf8_f2_e1, "Clean room white"), (9016, 0xf1_f1_ea, "Traffic white"), (9017, 0x29_29_2a, "Traffic black"),
    (9018, 0xc8_cb_c4, "Papyrus white"), (9022, 0x85_85_83, "Pearl light grey"),
    (9023, 0x78_7b_7a, "Pearl dark grey"),
];

#[cfg(test)]
pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    CLASSIC.into_iter().map(|(_, _, name)| name)
}
