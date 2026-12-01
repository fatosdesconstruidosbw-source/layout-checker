//! Mostra o que o app extrai de um PDF de layout.
//! Uso: cargo run --example ler_pdf -- caminho/do/arquivo.pdf

fn main() {
    let caminho = std::env::args().nth(1).expect("informe o caminho do PDF");
    let bytes = std::fs::read(&caminho).expect("não foi possível abrir o arquivo");
    let nome = std::path::Path::new(&caminho).file_name().unwrap().to_string_lossy().to_string();
    match layout_checker::importar::importar_pdf(&bytes, &nome) {
        Ok(imp) => {
            println!("Loja sugerida: {:?}", imp.loja_sugerida);
            println!("Cortes: {} (repetidos ignorados: {})", imp.total(), imp.repetidos);
            for s in &imp.secoes {
                println!("\n## {} ({})", s.nome, s.cortes.len());
                for c in &s.cortes {
                    println!("- {c}");
                }
            }
        }
        Err(e) => println!("Erro: {e}"),
    }
}
