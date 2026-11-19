//! The pictures and sample pages the built-in themes use (book covers, banners, PDFs), compiled in so
//! the server can serve them (`/public/assets/img/…`, `/public/assets/docs/…`) and publish them with the
//! storefront files.

pub const IMAGES: &[(&str, &[u8])] = &[
    ("favicon.png", include_bytes!("../../../assets/img/favicon.png")),
    ("accounting.jpg", include_bytes!("../../../assets/img/accounting.jpg")),
    ("agric.jpg", include_bytes!("../../../assets/img/agric.jpg")),
    ("back_3.jpg", include_bytes!("../../../assets/img/back_3.jpg")),
    ("back_4.jpg", include_bytes!("../../../assets/img/back_4.jpg")),
    ("bio_jamb.jpg", include_bytes!("../../../assets/img/bio_jamb.jpg")),
    ("biology.jpg", include_bytes!("../../../assets/img/biology.jpg")),
    ("both_ssce_and_utme.jpg", include_bytes!("../../../assets/img/both_ssce_and_utme.jpg")),
    ("chem_jamb.jpg", include_bytes!("../../../assets/img/chem_jamb.jpg")),
    ("chemistry.jpg", include_bytes!("../../../assets/img/chemistry.jpg")),
    ("civic.jpg", include_bytes!("../../../assets/img/civic.jpg")),
    ("commerce.jpg", include_bytes!("../../../assets/img/commerce.jpg")),
    ("crs.jpg", include_bytes!("../../../assets/img/crs.jpg")),
    ("crs_jamb.jpg", include_bytes!("../../../assets/img/crs_jamb.jpg")),
    ("daniella_owoeye_top_scorer_utme_2026.jpg", include_bytes!("../../../assets/img/daniella_owoeye_top_scorer_utme_2026.jpg")),
    ("data.jpg", include_bytes!("../../../assets/img/data.jpg")),
    ("david_deeper_life.jpg", include_bytes!("../../../assets/img/david_deeper_life.jpg")),
    ("economics.jpg", include_bytes!("../../../assets/img/economics.jpg")),
    ("emmanuella_with_prep50.jpg", include_bytes!("../../../assets/img/emmanuella_with_prep50.jpg")),
    ("eng_jamb.jpg", include_bytes!("../../../assets/img/eng_jamb.jpg")),
    ("english.jpg", include_bytes!("../../../assets/img/english.jpg")),
    ("further_maths.jpg", include_bytes!("../../../assets/img/further_maths.jpg")),
    ("geography.jpg", include_bytes!("../../../assets/img/geography.jpg")),
    ("gov_jamb.jpg", include_bytes!("../../../assets/img/gov_jamb.jpg")),
    ("government.jpg", include_bytes!("../../../assets/img/government.jpg")),
    ("jamb_art_bundle.jpg", include_bytes!("../../../assets/img/jamb_art_bundle.jpg")),
    ("jonathan_utme_2025_top_scorer.jpg", include_bytes!("../../../assets/img/jonathan_utme_2025_top_scorer.jpg")),
    ("literature.jpg", include_bytes!("../../../assets/img/literature.jpg")),
    ("maths.jpg", include_bytes!("../../../assets/img/maths.jpg")),
    ("maths_jamb.jpg", include_bytes!("../../../assets/img/maths_jamb.jpg")),
    ("nkem_obi_maltina_winner_2015.jpg", include_bytes!("../../../assets/img/nkem_obi_maltina_winner_2015.jpg")),
    ("phy_jamb.jpg", include_bytes!("../../../assets/img/phy_jamb.jpg")),
    ("physics.jpg", include_bytes!("../../../assets/img/physics.jpg")),
    ("sample_chemistry_electrolysis_sub_topic.jpg", include_bytes!("../../../assets/img/sample_chemistry_electrolysis_sub_topic.jpg")),
    ("sample_maths_table_of_content.jpg", include_bytes!("../../../assets/img/sample_maths_table_of_content.jpg")),
    ("sample_physics_current_electricity.jpg", include_bytes!("../../../assets/img/sample_physics_current_electricity.jpg")),
    ("ssce_agricultural_science_2007_2026.jpg", include_bytes!("../../../assets/img/ssce_agricultural_science_2007_2026.jpg")),
    ("ssce_biology_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_biology_1988_2026.jpg")),
    ("ssce_chemistry_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_chemistry_1988_2026.jpg")),
    ("ssce_civic_digital_technologies_2015_2026.jpg", include_bytes!("../../../assets/img/ssce_civic_digital_technologies_2015_2026.jpg")),
    ("ssce_commerce_marketing_2007_2026.jpg", include_bytes!("../../../assets/img/ssce_commerce_marketing_2007_2026.jpg")),
    ("ssce_crs_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_crs_1988_2026.jpg")),
    ("ssce_economics_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_economics_1988_2026.jpg")),
    ("ssce_english_language_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_english_language_1988_2026.jpg")),
    ("ssce_financial_account_2007_2026.jpg", include_bytes!("../../../assets/img/ssce_financial_account_2007_2026.jpg")),
    ("ssce_further_maths_2006_2026.jpg", include_bytes!("../../../assets/img/ssce_further_maths_2006_2026.jpg")),
    ("ssce_geography_2007_2026.jpg", include_bytes!("../../../assets/img/ssce_geography_2007_2026.jpg")),
    ("ssce_government_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_government_1988_2026.jpg")),
    ("ssce_literature_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_literature_1988_2026.jpg")),
    ("ssce_mathematics_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_mathematics_1988_2026.jpg")),
    ("ssce_physics_1988_2026.jpg", include_bytes!("../../../assets/img/ssce_physics_1988_2026.jpg")),
    ("ssce_sciences_bundle.jpg", include_bytes!("../../../assets/img/ssce_sciences_bundle.jpg")),
    ("waec_ad.jpg", include_bytes!("../../../assets/img/waec_ad.jpg")),
];

/// Sample pages (PDF) a theme can link to: `{{assets_url}}docs/<name>`.
pub const DOCS: &[(&str, &[u8])] = &[
    ("chemistry_electrolysis_sub_topic.pdf", include_bytes!("../../../assets/docs/chemistry_electrolysis_sub_topic.pdf")),
    ("maths_table_of_content.pdf", include_bytes!("../../../assets/docs/maths_table_of_content.pdf")),
    ("physics_current_electricity.pdf", include_bytes!("../../../assets/docs/physics_current_electricity.pdf")),
];

pub fn find(name: &str) -> Option<&'static [u8]> {
    IMAGES.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

pub fn find_doc(name: &str) -> Option<&'static [u8]> {
    DOCS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}
