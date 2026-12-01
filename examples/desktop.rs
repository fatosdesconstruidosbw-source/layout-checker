//! Roda o app no PC, numa janela com tamanho de celular.
//! Uso: cargo run --example desktop
//! Opcional:
//!   LAYOUT_DADOS=arquivo.json      onde salvar os dados (padrão: layout-checker-dados.json)
//!   LAYOUT_PDF=layout.pdf          importa este PDF ao abrir (se a loja ainda não existir)
//!   LAYOUT_DEMO=conferencia|busca|exportar|layout|revisao|pdf|corte   abre direto numa tela

fn main() -> eframe::Result {
    let demo = std::env::var("LAYOUT_DEMO").unwrap_or_default();
    let pdf = std::env::var("LAYOUT_PDF").ok();
    let dados = std::env::var("LAYOUT_DADOS").unwrap_or_else(|_| "layout-checker-dados.json".into());
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([400.0, 820.0])
            .with_title("Layout Checker"),
        ..Default::default()
    };
    eframe::run_native(
        "Layout Checker",
        options,
        Box::new(move |cc| {
            Ok(Box::new(layout_checker::App::new(cc, dados.into()).demo(&demo, pdf.as_deref())))
        }),
    )
}
