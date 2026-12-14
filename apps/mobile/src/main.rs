fn main() {
    tracing_subscriber::fmt::init();

    #[cfg(feature = "mobile")]
    {
        dioxus::launch(adm_mobile::MobileApp);
    }

    #[cfg(not(feature = "mobile"))]
    {
        println!(
            "adm-mobile built in headless/library verification mode. \
             Build for iOS/Android with: dx build -p adm-mobile --features mobile --platform ios|android"
        );
    }
}
