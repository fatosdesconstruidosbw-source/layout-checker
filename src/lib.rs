//! Layout Checker: conferência do abastecimento da geladeira de autosserviço
//! do açougue conforme o layout de cada loja.
//!
//! - `dados`:      lojas, cortes, conferência e texto de exportação (com testes)
//! - `importar`:   leitura do layout a partir do PDF (grade do planograma)
//! - `leitor_pdf`: leitor do conteúdo do PDF (texto com posição e linhas)
//! - `arquivos`:   busca de PDFs nas pastas do celular
//! - `plataforma`: área de transferência, compartilhar e permissões (Android)
//! - `ui`:         telas (egui)
//!
//! No Android o ponto de entrada é `android_main`. No PC use `cargo run --example desktop`.

pub mod arquivos;
pub mod dados;
pub mod importar;
mod leitor_pdf;
mod plataforma;
mod ui;

pub use ui::App;

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));

    let pasta = app
        .internal_data_path()
        .unwrap_or_else(|| std::path::PathBuf::from("/data/data/com.bwsmartapps.layoutchecker/files"));
    let arquivo = pasta.join("dados.json");
    plataforma::definir_app(app.clone());

    let options = eframe::NativeOptions {
        android_app: Some(app),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "Layout Checker",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, arquivo)))),
    ) {
        log::error!("Erro ao iniciar o app: {e}");
    }
}
