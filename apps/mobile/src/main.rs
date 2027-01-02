fn main() {
    tracing_subscriber::fmt::init();

    #[cfg(feature = "desktop-preview")]
    {
        let (app, _rx) = adm_mobile::MobileApp::start_in_process();
        if let Err(err) = ironside::run_window("ADM Mobile Preview", 430, 860, app) {
            eprintln!("adm-mobile: {err}");
            std::process::exit(1);
        }
    }

    #[cfg(not(feature = "desktop-preview"))]
    {
        let (app, _rx) = adm_mobile::MobileApp::start_in_process();
        if let Err(err) = ironside::AppBuilder::new("ADM Mobile")
            .size(430, 860)
            .run_headless(app)
        {
            eprintln!("adm-mobile headless verification failed: {err}");
            std::process::exit(1);
        }
    }
}
