//! Interface (egui). A digitação usa um teclado próprio na tela, porque o
//! teclado do Android não abre de forma confiável em apps nativos.

use std::path::PathBuf;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Margin, RichText, Sense, Stroke, TextStyle, Vec2,
};

use crate::arquivos::{self, ArquivoPdf, Item};
use crate::dados::{chave, limpar_nome, normalizar_loja, Banco, Ordem};
use crate::importar::{importar_pdf, Importacao};
use crate::plataforma;

// ---------------------------------------------------------------------------
// Cores
// ---------------------------------------------------------------------------

const FUNDO: Color32 = Color32::from_rgb(0x11, 0x13, 0x17);
const PAINEL: Color32 = Color32::from_rgb(0x1c, 0x1f, 0x26);
const CAMPO: Color32 = Color32::from_rgb(0x24, 0x28, 0x31);
const CAMPO_ATIVO: Color32 = Color32::from_rgb(0x2c, 0x31, 0x3c);
const BORDA: Color32 = Color32::from_rgb(0x36, 0x3b, 0x47);
const TECLA: Color32 = Color32::from_rgb(0x2a, 0x2e, 0x37);
const TECLA_ESP: Color32 = Color32::from_rgb(0x3a, 0x3f, 0x4b);
/// Cor principal (laranja das lojas).
const DESTAQUE: Color32 = Color32::from_rgb(0xf5, 0x7c, 0x00);
const TEXTO: Color32 = Color32::from_rgb(0xf2, 0xf3, 0xf5);
const TEXTO_FRACO: Color32 = Color32::from_rgb(0x9a, 0xa0, 0xab);
const VERDE: Color32 = Color32::from_rgb(0x1f, 0x9d, 0x55);
const VERDE_CLARO: Color32 = Color32::from_rgb(0x34, 0xc7, 0x59);
const VERMELHO: Color32 = Color32::from_rgb(0xff, 0x5a, 0x52);
/// Títulos das seções.
const AMARELO: Color32 = Color32::from_rgb(0xff, 0xab, 0x40);

// ---------------------------------------------------------------------------
// Teclado da tela
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CampoId {
    Busca,
    Campo1,
    Campo2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TipoTeclado {
    Texto,
    Numero,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Acao {
    Ch(char),
    Apagar,
    Ok,
}

#[derive(Default)]
struct Teclado {
    ativo: Option<CampoId>,
    tipo: Option<TipoTeclado>,
    pendentes: Vec<Acao>,
    maiuscula: bool,
    acentos: bool,
    /// O campo ativo foi desenhado neste quadro?
    visto: bool,
}

impl Teclado {
    fn fechar(&mut self) {
        self.ativo = None;
        self.tipo = None;
        self.pendentes.clear();
    }
}

/// Campo de texto que usa o teclado da tela. Devolve `true` quando o usuário toca em OK.
fn campo(ui: &mut egui::Ui, t: &mut Teclado, id: CampoId, texto: &mut String, dica: &str, tipo: TipoTeclado) -> bool {
    let mut ok = false;
    let ativo = t.ativo == Some(id);
    if ativo {
        t.visto = true;
        for a in t.pendentes.drain(..) {
            match a {
                Acao::Ch(c) => {
                    if texto.chars().count() < 120 {
                        texto.push(c);
                    }
                }
                Acao::Apagar => {
                    texto.pop();
                }
                Acao::Ok => ok = true,
            }
        }
    }

    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(10),
        if ativo { CAMPO_ATIVO } else { CAMPO },
        Stroke::new(if ativo { 2.0 } else { 1.0 }, if ativo { DESTAQUE } else { BORDA }),
        egui::StrokeKind::Inside,
    );
    let fonte = FontId::proportional(19.0);
    let mut area = rect.shrink2(Vec2::new(14.0, 0.0));
    if id == CampoId::Busca {
        icone_lupa(p, egui::pos2(area.left() + 8.0, area.center().y), TEXTO_FRACO);
        area.min.x += 28.0;
    }
    let painter = p.with_clip_rect(area);
    if texto.is_empty() {
        painter.text(area.left_center(), Align2::LEFT_CENTER, dica, fonte.clone(), TEXTO_FRACO);
        if ativo {
            painter.rect_filled(
                egui::Rect::from_center_size(area.left_center() + Vec2::new(1.0, 0.0), Vec2::new(2.0, 24.0)),
                0.0,
                DESTAQUE,
            );
        }
    } else {
        let galley = painter.layout_no_wrap(texto.clone(), fonte, TEXTO);
        // Se o texto não cabe, mostra o final (onde está o cursor).
        let extra = (galley.size().x + 4.0 - area.width()).max(0.0);
        let pos = egui::pos2(area.left() - extra, area.center().y - galley.size().y / 2.0);
        let fim = pos.x + galley.size().x;
        painter.galley(pos, galley, TEXTO);
        if ativo {
            painter.rect_filled(
                egui::Rect::from_center_size(egui::pos2(fim + 2.0, area.center().y), Vec2::new(2.0, 24.0)),
                0.0,
                DESTAQUE,
            );
        }
    }
    if resp.clicked() && !ativo {
        t.ativo = Some(id);
        t.tipo = Some(tipo);
        t.pendentes.clear();
        t.acentos = false;
        t.maiuscula = tipo == TipoTeclado::Texto && texto.is_empty();
        t.visto = true;
    }
    if ok {
        t.fechar();
    }
    ok
}

const LINHAS_LETRAS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjklç", "zxcvbnm"];
const LINHAS_ACENTOS: [&str; 4] = ["1234567890", "áàâãéêíóôõ", "úüç()/,+&º", "-.:;'\"%"];

fn tecla(ui: &mut egui::Ui, rotulo: &str, w: f32, h: f32, fundo: Color32, cor: Color32, tamanho: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let f = if resp.is_pointer_button_down_on() { BORDA } else { fundo };
    ui.painter().rect_filled(rect, CornerRadius::same(8), f);
    match rotulo {
        "⌫" => icone_apagar(ui.painter(), rect.center(), cor),
        "⇧" => icone_shift(ui.painter(), rect.center(), cor, false),
        "⬆" => icone_shift(ui.painter(), rect.center(), cor, true),
        _ => {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, rotulo, FontId::proportional(tamanho), cor);
        }
    }
    resp.clicked()
}

fn painel_teclado(ui: &mut egui::Ui, t: &mut Teclado) {
    let tipo = t.tipo.unwrap_or(TipoTeclado::Texto);
    egui::Panel::bottom("teclado")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(PAINEL).inner_margin(Margin { left: 10, right: 10, top: 10, bottom: 10 }))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);
            let largura = ui.available_width();
            let altura_tela = ui.ctx().content_rect().height();
            match tipo {
                TipoTeclado::Numero => {
                    let h = (altura_tela * 0.075).clamp(48.0, 64.0);
                    let w = (largura - 10.0) / 3.0;
                    for linha in [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]] {
                        ui.horizontal(|ui| {
                            for k in linha {
                                if tecla(ui, k, w, h, TECLA, TEXTO, 26.0) {
                                    t.pendentes.push(Acao::Ch(k.chars().next().unwrap()));
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        if tecla(ui, "⌫", w, h, TECLA_ESP, TEXTO, 24.0) {
                            t.pendentes.push(Acao::Apagar);
                        }
                        if tecla(ui, "0", w, h, TECLA, TEXTO, 26.0) {
                            t.pendentes.push(Acao::Ch('0'));
                        }
                        if tecla(ui, "OK", w, h, DESTAQUE, Color32::WHITE, 22.0) {
                            t.pendentes.push(Acao::Ok);
                        }
                    });
                }
                TipoTeclado::Texto => {
                    let h = (altura_tela * 0.065).clamp(44.0, 58.0);
                    let w = (largura - 9.0 * 5.0) / 10.0;
                    let linhas = if t.acentos { LINHAS_ACENTOS } else { LINHAS_LETRAS };
                    for (i, linha) in linhas.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let chars: Vec<char> = linha.chars().collect();
                            if i == 3 {
                                // Shift + letras + apagar.
                                let lado = (largura - chars.len() as f32 * (w + 5.0) - 5.0) / 2.0;
                                let rot = if t.maiuscula { "⬆" } else { "⇧" };
                                let cor = if t.maiuscula { DESTAQUE } else { TEXTO };
                                if tecla(ui, rot, lado, h, TECLA_ESP, cor, 22.0) {
                                    t.maiuscula = !t.maiuscula;
                                }
                            } else if chars.len() < 10 {
                                ui.add_space((largura - chars.len() as f32 * (w + 5.0)) / 2.0);
                            }
                            for c in &chars {
                                let mostrar: String =
                                    if t.maiuscula { c.to_uppercase().collect() } else { c.to_string() };
                                if tecla(ui, &mostrar, w, h, TECLA, TEXTO, 21.0) {
                                    for m in mostrar.chars() {
                                        t.pendentes.push(Acao::Ch(m));
                                    }
                                    t.maiuscula = false;
                                }
                            }
                            if i == 3 {
                                let lado = (largura - chars.len() as f32 * (w + 5.0) - 5.0) / 2.0;
                                if tecla(ui, "⌫", lado, h, TECLA_ESP, TEXTO, 22.0) {
                                    t.pendentes.push(Acao::Apagar);
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        let w_lado = (largura - 15.0) * 0.18;
                        let w_esp = largura - 15.0 - w_lado * 3.0;
                        let rot = if t.acentos { "abc" } else { "áç?" };
                        if tecla(ui, rot, w_lado, h, TECLA_ESP, TEXTO, 19.0) {
                            t.acentos = !t.acentos;
                        }
                        if tecla(ui, "-", w_lado, h, TECLA, TEXTO, 22.0) {
                            t.pendentes.push(Acao::Ch('-'));
                        }
                        if tecla(ui, "espaço", w_esp, h, TECLA, TEXTO_FRACO, 17.0) {
                            t.pendentes.push(Acao::Ch(' '));
                        }
                        if tecla(ui, "OK", w_lado, h, DESTAQUE, Color32::WHITE, 20.0) {
                            t.pendentes.push(Acao::Ok);
                        }
                    });
                }
            }
        });
}

/// Teclado físico (PC ou teclado bluetooth): vira ações do campo ativo.
fn teclado_fisico(ctx: &egui::Context, t: &mut Teclado) {
    if t.ativo.is_none() {
        return;
    }
    let numero = t.tipo == Some(TipoTeclado::Numero);
    ctx.input(|i| {
        for e in &i.events {
            match e {
                egui::Event::Text(s) => {
                    for c in s.chars() {
                        if !numero || c.is_ascii_digit() {
                            t.pendentes.push(Acao::Ch(c));
                        }
                    }
                }
                egui::Event::Key { key: Key::Backspace, pressed: true, .. } => t.pendentes.push(Acao::Apagar),
                egui::Event::Key { key: Key::Enter, pressed: true, .. } => t.pendentes.push(Acao::Ok),
                _ => {}
            }
        }
    });
}


// ---------------------------------------------------------------------------
// Ícones desenhados (a fonte padrão não tem esses símbolos)
// ---------------------------------------------------------------------------

fn icone_check(p: &egui::Painter, c: egui::Pos2, r: f32, cor: Color32) {
    let pts = vec![c + Vec2::new(-0.5 * r, 0.0), c + Vec2::new(-0.12 * r, 0.4 * r), c + Vec2::new(0.55 * r, -0.4 * r)];
    p.add(egui::Shape::line(pts, Stroke::new(r * 0.22, cor)));
}

fn icone_olho(p: &egui::Painter, c: egui::Pos2, cor: Color32, riscado: bool) {
    let st = Stroke::new(2.0, cor);
    let mut cima = Vec::new();
    let mut baixo = Vec::new();
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        let x = -11.0 + 22.0 * t;
        let y = 7.0 * (std::f32::consts::PI * t).sin();
        cima.push(c + Vec2::new(x, -y));
        baixo.push(c + Vec2::new(x, y));
    }
    p.add(egui::Shape::line(cima, st));
    p.add(egui::Shape::line(baixo, st));
    p.circle_filled(c, 3.2, cor);
    if riscado {
        p.line_segment([c + Vec2::new(-10.0, -9.0), c + Vec2::new(10.0, 9.0)], Stroke::new(2.4, cor));
    }
}

fn icone_lixeira(p: &egui::Painter, c: egui::Pos2, cor: Color32) {
    let st = Stroke::new(2.0, cor);
    let corpo = egui::Rect::from_min_max(c + Vec2::new(-6.0, -4.0), c + Vec2::new(6.0, 9.0));
    p.rect_stroke(corpo, CornerRadius::same(2), st, egui::StrokeKind::Middle);
    p.line_segment([c + Vec2::new(-9.0, -6.5), c + Vec2::new(9.0, -6.5)], st);
    p.line_segment([c + Vec2::new(-3.0, -9.5), c + Vec2::new(3.0, -9.5)], st);
    p.line_segment([c + Vec2::new(-2.0, -1.0), c + Vec2::new(-2.0, 6.0)], Stroke::new(1.5, cor));
    p.line_segment([c + Vec2::new(2.0, -1.0), c + Vec2::new(2.0, 6.0)], Stroke::new(1.5, cor));
}

fn icone_lupa(p: &egui::Painter, c: egui::Pos2, cor: Color32) {
    p.circle_stroke(c + Vec2::new(-2.0, -2.0), 6.5, Stroke::new(2.0, cor));
    p.line_segment([c + Vec2::new(3.0, 3.0), c + Vec2::new(8.0, 8.0)], Stroke::new(2.5, cor));
}

fn icone_pasta(p: &egui::Painter, c: egui::Pos2, cor: Color32) {
    let aba = egui::Rect::from_min_max(c + Vec2::new(-12.0, -10.0), c + Vec2::new(-2.0, -5.0));
    p.rect_filled(aba, CornerRadius::same(2), cor);
    let corpo = egui::Rect::from_min_max(c + Vec2::new(-12.0, -7.0), c + Vec2::new(12.0, 9.0));
    p.rect_filled(corpo, CornerRadius::same(3), cor);
}

fn icone_apagar(p: &egui::Painter, c: egui::Pos2, cor: Color32) {
    let st = Stroke::new(2.0, cor);
    let pts = vec![
        c + Vec2::new(-13.0, 0.0),
        c + Vec2::new(-6.0, -8.0),
        c + Vec2::new(12.0, -8.0),
        c + Vec2::new(12.0, 8.0),
        c + Vec2::new(-6.0, 8.0),
    ];
    p.add(egui::Shape::closed_line(pts, st));
    p.line_segment([c + Vec2::new(-1.0, -3.5), c + Vec2::new(6.0, 3.5)], st);
    p.line_segment([c + Vec2::new(6.0, -3.5), c + Vec2::new(-1.0, 3.5)], st);
}

fn icone_shift(p: &egui::Painter, c: egui::Pos2, cor: Color32, cheio: bool) {
    let pts = vec![
        c + Vec2::new(0.0, -10.0),
        c + Vec2::new(10.0, 1.0),
        c + Vec2::new(4.5, 1.0),
        c + Vec2::new(4.5, 9.0),
        c + Vec2::new(-4.5, 9.0),
        c + Vec2::new(-4.5, 1.0),
        c + Vec2::new(-10.0, 1.0),
    ];
    if cheio {
        p.add(egui::Shape::convex_polygon(vec![pts[0], pts[1], pts[6]], cor, Stroke::NONE));
        p.rect_filled(egui::Rect::from_min_max(pts[5], pts[3]), 0.0, cor);
    } else {
        p.add(egui::Shape::closed_line(pts, Stroke::new(2.0, cor)));
    }
}

/// Botão quadrado com ícone de lixeira. Devolve o clique.
fn botao_lixeira(ui: &mut egui::Ui, rect: egui::Rect, id: egui::Id) -> bool {
    let lixeira = egui::Rect::from_center_size(egui::pos2(rect.right() - 28.0, rect.center().y), Vec2::new(44.0, 44.0));
    let r = ui.interact(lixeira, id, Sense::click());
    ui.painter().rect_filled(lixeira, CornerRadius::same(10), if r.is_pointer_button_down_on() { BORDA } else { CAMPO });
    icone_lixeira(ui.painter(), lixeira.center(), VERMELHO);
    r.clicked()
}

// ---------------------------------------------------------------------------
// Estado das telas
// ---------------------------------------------------------------------------

#[derive(Clone, PartialEq, Debug)]
enum Tela {
    Lojas,
    Conferencia(String),
    Layout(String),
    /// Escolher o PDF. `Some(loja)` = importar para essa loja.
    EscolherPdf(Option<String>),
    Revisao,
}

enum Dialogo {
    NovaLoja { numero: String, erro: String },
    RenomearLoja { loja: String, numero: String, erro: String },
    ExcluirLoja { loja: String },
    Corte { loja: String, id: Option<u64>, nome: String, secao: String, erro: String },
    ExcluirCorte { loja: String, id: u64, nome: String },
    RenomearSecao { loja: String, antiga: String, nova: String, erro: String },
    Resetar { loja: String },
    Exportar { texto: String },
    ItemRevisao { secao: usize, item: usize, nome: String, erro: String },
    Mensagem { titulo: String, texto: String },
}

struct Revisao {
    imp: Importacao,
    arquivo: String,
    loja: String,
    /// Loja de origem (quando veio do editor de layout).
    loja_fixa: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum AbaPdf {
    Recentes,
    Pastas,
}

struct NavegadorPdf {
    aba: AbaPdf,
    recentes: Option<Vec<ArquivoPdf>>,
    pasta: PathBuf,
    itens: Result<Vec<Item>, String>,
    permissao: bool,
}

pub struct App {
    banco: Banco,
    tela: Tela,
    dialogo: Option<Dialogo>,
    teclado: Teclado,
    busca: String,
    ordem: Ordem,
    revisao: Option<Revisao>,
    navegador: Option<NavegadorPdf>,
    aviso: Option<(String, f64)>,
    /// Margens das barras do sistema (topo, base, esquerda, direita), em pontos.
    margens: Option<[f32; 4]>,
    margens_quando: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, arquivo_dados: PathBuf) -> Self {
        configurar_estilo(&cc.egui_ctx);
        App {
            banco: Banco::carregar(&arquivo_dados),
            tela: Tela::Lojas,
            dialogo: None,
            teclado: Teclado::default(),
            busca: String::new(),
            ordem: Ordem::Cadastro,
            revisao: None,
            navegador: None,
            aviso: None,
            margens: None,
            margens_quando: -10.0,
        }
    }

    /// Reserva o espaço da barra de status, da barra de navegação e dos recortes da tela.
    fn area_segura(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let agora = ctx.input(|i| i.time);
        if self.margens.is_none() || agora - self.margens_quando > 2.0 {
            self.margens_quando = agora;
            if let Some(m) = plataforma::margens_sistema(ctx.pixels_per_point()) {
                self.margens = Some(m);
            }
        }
        // Sem informação do sistema no Android: usa um valor seguro.
        let padrao = if cfg!(target_os = "android") { [28.0, 20.0, 0.0, 0.0] } else { [0.0; 4] };
        let [topo, base, esq, dir] = self.margens.unwrap_or(padrao);
        let vazio = egui::Frame::new().fill(FUNDO);
        if topo > 0.0 {
            egui::Panel::top("seguro_topo").exact_size(topo).resizable(false).show_separator_line(false).frame(vazio).show(ui, |_| {});
        }
        if base > 0.0 {
            egui::Panel::bottom("seguro_base").exact_size(base).resizable(false).show_separator_line(false).frame(vazio).show(ui, |_| {});
        }
        if esq > 0.0 {
            egui::Panel::left("seguro_esq").exact_size(esq).resizable(false).show_separator_line(false).frame(vazio).show(ui, |_| {});
        }
        if dir > 0.0 {
            egui::Panel::right("seguro_dir").exact_size(dir).resizable(false).show_separator_line(false).frame(vazio).show(ui, |_| {});
        }
    }

    /// Para o exemplo do PC: abre direto numa tela.
    pub fn demo(mut self, tela: &str, pdf: Option<&str>) -> Self {
        if let Some(p) = pdf {
            if let Ok(bytes) = std::fs::read(p) {
                let nome = std::path::Path::new(p).file_name().unwrap().to_string_lossy().to_string();
                if let Ok(imp) = importar_pdf(&bytes, &nome) {
                    let loja = imp.loja_sugerida.clone().unwrap_or_else(|| "01".into());
                    if self.banco.loja(&loja).is_none() {
                        let _ = self.banco.adicionar_loja(&loja);
                        let _ = self.banco.aplicar_importacao(&loja, &imp);
                    }
                    self.revisao = Some(Revisao { imp, arquivo: nome, loja, loja_fixa: None });
                }
            }
        }
        let primeira = self.banco.lojas.first().map(|l| l.numero.clone()).unwrap_or_default();
        match tela {
            "conferencia" => {
                if let Some(l) = self.banco.loja_mut(&primeira) {
                    let ids: Vec<u64> = l.cortes.iter().step_by(3).map(|c| c.id).collect();
                    for id in ids {
                        l.marcar(id);
                    }
                }
                self.tela = Tela::Conferencia(primeira)
            }
            "busca" => {
                self.tela = Tela::Conferencia(primeira);
                self.busca = "pica".into();
                self.teclado.ativo = Some(CampoId::Busca);
                self.teclado.tipo = Some(TipoTeclado::Texto);
            }
            "exportar" => {
                if let Some(l) = self.banco.loja_mut(&primeira) {
                    let ids: Vec<u64> = l.cortes.iter().filter(|c| c.nome.len() % 5 != 0).map(|c| c.id).collect();
                    for id in ids {
                        l.marcar(id);
                    }
                    let texto = l.texto_exportacao();
                    self.dialogo = Some(Dialogo::Exportar { texto });
                }
                self.tela = Tela::Conferencia(primeira)
            }
            "layout" => self.tela = Tela::Layout(primeira),
            "ocultas" => {
                if let Some(l) = self.banco.loja_mut(&primeira) {
                    for s in ["Churrasco", "Cortes Tradicionais", "Cortes Especiais"] {
                        l.alternar_secao(s);
                    }
                    let texto = l.texto_exportacao();
                    if std::env::var("LAYOUT_TEXTO").is_ok() {
                        self.dialogo = Some(Dialogo::Exportar { texto });
                    }
                }
                self.tela = Tela::Conferencia(primeira);
                self.ordem = Ordem::Cadastro;
            }
            "revisao" => self.tela = Tela::Revisao,
            "pdf" => self.abrir_navegador(None),
            "corte" => {
                self.tela = Tela::Layout(primeira.clone());
                self.dialogo = Some(Dialogo::Corte {
                    loja: primeira,
                    id: None,
                    nome: "Picanha Suína".into(),
                    secao: "Cortes Suínos".into(),
                    erro: String::new(),
                });
                self.teclado.ativo = Some(CampoId::Campo1);
                self.teclado.tipo = Some(TipoTeclado::Texto);
            }
            _ => {}
        }
        self
    }

    fn salvar(&mut self) {
        if let Err(e) = self.banco.salvar() {
            self.avisar(&e);
        }
    }

    fn avisar(&mut self, texto: &str) {
        self.aviso = Some((texto.to_string(), -1.0));
    }

    fn ir(&mut self, tela: Tela) {
        self.teclado.fechar();
        if matches!(tela, Tela::Conferencia(_) | Tela::Layout(_)) && !matches!(self.tela, Tela::Conferencia(_) | Tela::Layout(_)) {
            self.busca.clear();
            self.ordem = Ordem::Cadastro;
        }
        self.tela = tela;
    }

    fn voltar(&mut self) {
        if self.teclado.ativo.is_some() {
            self.teclado.fechar();
            return;
        }
        if self.dialogo.is_some() {
            self.dialogo = None;
            return;
        }
        match self.tela.clone() {
            Tela::Lojas => {}
            Tela::Conferencia(_) => self.ir(Tela::Lojas),
            Tela::Layout(l) => self.ir(Tela::Conferencia(l)),
            Tela::EscolherPdf(Some(l)) => self.ir(Tela::Layout(l)),
            Tela::EscolherPdf(None) => self.ir(Tela::Lojas),
            Tela::Revisao => {
                let destino = self.revisao.as_ref().and_then(|r| r.loja_fixa.clone());
                self.revisao = None;
                self.ir(match destino {
                    Some(l) => Tela::Layout(l),
                    None => Tela::Lojas,
                });
            }
        }
    }

    fn abrir_navegador(&mut self, loja: Option<String>) {
        let raiz = plataforma::pasta_raiz();
        let pasta = plataforma::pastas_pdf().into_iter().find(|p| p.is_dir()).unwrap_or_else(|| raiz.clone());
        self.navegador = Some(NavegadorPdf {
            aba: AbaPdf::Recentes,
            recentes: None,
            itens: arquivos::listar_pasta(&pasta),
            pasta,
            permissao: plataforma::tem_permissao_arquivos(),
        });
        self.ir(Tela::EscolherPdf(loja));
    }

    fn importar_arquivo(&mut self, a: &ArquivoPdf, loja: Option<String>) {
        let bytes = match std::fs::read(&a.caminho) {
            Ok(b) => b,
            Err(_) => {
                self.dialogo = Some(Dialogo::Mensagem {
                    titulo: "Não foi possível abrir".into(),
                    texto: "O app não conseguiu ler este arquivo. Verifique a permissão de acesso aos arquivos.".into(),
                });
                return;
            }
        };
        match importar_pdf(&bytes, &a.nome) {
            Ok(imp) => {
                let numero = loja.clone().or_else(|| imp.loja_sugerida.clone()).unwrap_or_default();
                self.revisao = Some(Revisao { imp, arquivo: a.nome.clone(), loja: numero, loja_fixa: loja });
                self.ir(Tela::Revisao);
            }
            Err(e) => {
                self.dialogo = Some(Dialogo::Mensagem { titulo: "Não foi possível importar".into(), texto: e });
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(Key::BrowserBack) || i.key_pressed(Key::Escape)) {
            if self.teclado.ativo.is_none() && self.dialogo.is_none() && self.tela == Tela::Lojas {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.voltar();
            }
        }

        self.area_segura(ui);
        teclado_fisico(&ctx, &mut self.teclado);
        self.teclado.visto = false;
        if self.teclado.ativo.is_some() {
            painel_teclado(ui, &mut self.teclado);
        }

        if let Some(mut d) = self.dialogo.take() {
            let manter = self.desenhar_dialogo(ui, &mut d);
            if manter && self.dialogo.is_none() {
                self.dialogo = Some(d);
            }
        } else {
            match self.tela.clone() {
                Tela::Lojas => self.tela_lojas(ui),
                Tela::Conferencia(l) => self.tela_conferencia(ui, &l),
                Tela::Layout(l) => self.tela_layout(ui, &l),
                Tela::EscolherPdf(l) => self.tela_pdf(ui, l),
                Tela::Revisao => self.tela_revisao(ui),
            }
        }

        // Campo ativo sumiu da tela: fecha o teclado.
        if self.teclado.ativo.is_some() && !self.teclado.visto {
            self.teclado.fechar();
        }
        self.teclado.pendentes.clear();

        self.desenhar_aviso(&ctx);
    }
}

// ---------------------------------------------------------------------------
// Peças da interface
// ---------------------------------------------------------------------------

fn configurar_estilo(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = FUNDO;
    visuals.window_fill = FUNDO;
    visuals.extreme_bg_color = CAMPO;
    visuals.override_text_color = Some(TEXTO);
    visuals.selection.bg_fill = DESTAQUE;
    visuals.widgets.inactive.weak_bg_fill = CAMPO;
    visuals.widgets.hovered.weak_bg_fill = CAMPO_ATIVO;
    visuals.widgets.active.weak_bg_fill = BORDA;
    ctx.set_visuals_of(egui::Theme::Dark, visuals.clone());
    ctx.set_visuals_of(egui::Theme::Light, visuals);
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.text_styles.insert(TextStyle::Body, FontId::proportional(18.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(18.0));
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(26.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(14.0));
        s.spacing.interact_size = Vec2::new(40.0, 40.0);
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = false;
        s.interaction.selectable_labels = false;
    });
}

fn cabecalho(ui: &mut egui::Ui, voltar: Option<&str>, titulo: &str, direita: Option<&str>) -> (bool, bool) {
    let mut r = (false, false);
    egui::Panel::top("cabecalho")
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 12, bottom: 10 }))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(v) = voltar {
                    let b = egui::Button::new(RichText::new(format!("‹ {v}")).size(18.0).color(DESTAQUE))
                        .fill(PAINEL)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(10));
                    if ui.add(b.min_size(Vec2::new(0.0, 42.0))).clicked() {
                        r.0 = true;
                    }
                    ui.add_space(6.0);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(d) = direita {
                        let b = egui::Button::new(RichText::new(d).size(18.0).color(TEXTO))
                            .fill(PAINEL)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(10));
                        if ui.add(b.min_size(Vec2::new(0.0, 42.0))).clicked() {
                            r.1 = true;
                        }
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(titulo).size(22.0).strong().color(TEXTO)).truncate());
                    });
                });
            });
        });
    r
}

fn area_central(ui: &mut egui::Ui, id: &str, conteudo: impl FnOnce(&mut egui::Ui)) {
    egui::CentralPanel::no_frame()
        .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin::symmetric(20, 4)))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                conteudo(ui);
                ui.add_space(16.0);
            });
        });
}

/// Botão largo. `estilo`: 0 normal, 1 destaque, 2 perigo.
fn botao(ui: &mut egui::Ui, texto: &str, w: f32, estilo: u8) -> bool {
    let (fundo, cor, borda) = match estilo {
        1 => (DESTAQUE, Color32::WHITE, Stroke::NONE),
        2 => (PAINEL, VERMELHO, Stroke::new(1.0, VERMELHO)),
        _ => (CAMPO, TEXTO, Stroke::NONE),
    };
    let b = egui::Button::new(RichText::new(texto).size(18.0).color(cor))
        .fill(fundo)
        .stroke(borda)
        .corner_radius(CornerRadius::same(12));
    ui.add_sized([w, 50.0], b).clicked()
}

fn dois_botoes(ui: &mut egui::Ui, a: (&str, u8), b: (&str, u8)) -> (bool, bool) {
    let w = (ui.available_width() - 8.0) / 2.0;
    let mut r = (false, false);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        r.0 = botao(ui, a.0, w, a.1);
        r.1 = botao(ui, b.0, w, b.1);
    });
    r
}

fn cartao<R>(ui: &mut egui::Ui, conteudo: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(PAINEL)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            conteudo(ui)
        })
        .inner
}

fn texto_fraco(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(t).size(15.0).color(TEXTO_FRACO));
}

fn erro(ui: &mut egui::Ui, t: &str) {
    if !t.is_empty() {
        ui.label(RichText::new(t).size(16.0).color(VERMELHO));
    }
}

/// Linha clicável com texto que quebra linha. Devolve a resposta e o retângulo.
fn linha_texto(
    ui: &mut egui::Ui,
    texto: &str,
    fundo: Color32,
    cor: Color32,
    margem_esq: f32,
    margem_dir: f32,
) -> (egui::Response, egui::Rect) {
    let w = ui.available_width();
    let galley = ui.painter().layout(
        texto.to_string(),
        FontId::proportional(18.0),
        cor,
        (w - margem_esq - margem_dir).max(40.0),
    );
    let h = (galley.size().y + 24.0).max(54.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let f = if resp.is_pointer_button_down_on() { BORDA } else { fundo };
    ui.painter().rect_filled(rect, CornerRadius::same(12), f);
    let pos = egui::pos2(rect.left() + margem_esq, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, cor);
    (resp, rect)
}

fn linha_corte(ui: &mut egui::Ui, nome: &str, ok: bool) -> bool {
    let (fundo, cor) = if ok { (VERDE, Color32::WHITE) } else { (PAINEL, TEXTO) };
    let (resp, rect) = linha_texto(ui, nome, fundo, cor, 52.0, 14.0);
    let c = egui::pos2(rect.left() + 26.0, rect.center().y);
    if ok {
        ui.painter().circle_filled(c, 13.0, Color32::WHITE);
        icone_check(ui.painter(), c, 13.0, VERDE);
    } else {
        ui.painter().circle_stroke(c, 12.0, Stroke::new(2.0, TEXTO_FRACO));
    }
    resp.clicked()
}

fn titulo_secao(ui: &mut egui::Ui, nome: &str, direita: &str) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(nome.to_uppercase()).size(15.0).strong().color(AMARELO));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(direita).size(15.0).color(TEXTO_FRACO));
        });
    });
}

/// Título da seção na conferência, com o botão de olho. Devolve `true` ao tocar no olho.
fn cabecalho_secao(ui: &mut egui::Ui, nome: &str, contagem: &str, oculta: bool) -> bool {
    ui.add_space(6.0);
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
    let olho = egui::Rect::from_min_size(egui::pos2(rect.right() - 52.0, rect.top()), Vec2::new(52.0, 44.0));
    let r = ui.interact(olho, ui.scope_id().with(("olho", nome)), Sense::click());
    let p = ui.painter();
    let cor_nome = if oculta { TEXTO_FRACO } else { AMARELO };
    let pc = p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(olho.left() - 70.0, rect.bottom())));
    pc.text(rect.left_center(), Align2::LEFT_CENTER, nome.to_uppercase(), FontId::proportional(15.0), cor_nome);
    let direita = if oculta { "Oculta".to_string() } else { contagem.to_string() };
    p.text(egui::pos2(olho.left() - 6.0, rect.center().y), Align2::RIGHT_CENTER, direita, FontId::proportional(15.0), TEXTO_FRACO);
    let fundo = if r.is_pointer_button_down_on() { BORDA } else if oculta { PAINEL } else { CAMPO };
    let botao = olho.shrink2(Vec2::new(4.0, 4.0));
    p.rect_filled(botao, CornerRadius::same(10), fundo);
    icone_olho(p, botao.center(), if oculta { TEXTO_FRACO } else { TEXTO }, oculta);
    r.clicked()
}

fn barra_progresso(ui: &mut egui::Ui, feitos: usize, total: usize) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), CAMPO);
    if total > 0 {
        let mut r = rect;
        r.set_width(w * feitos as f32 / total as f32);
        ui.painter().rect_filled(r, CornerRadius::same(4), VERDE_CLARO);
    }
}

// ---------------------------------------------------------------------------
// Telas
// ---------------------------------------------------------------------------

impl App {
    fn tela_lojas(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("acoes_lojas")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 8, bottom: 14 }))
            .show(ui, |ui| {
                let (nova, importar) = dois_botoes(ui, ("+ Nova loja", 0), ("Importar PDF", 1));
                if nova {
                    self.dialogo = Some(Dialogo::NovaLoja { numero: String::new(), erro: String::new() });
                }
                if importar {
                    self.abrir_navegador(None);
                }
            });
        let mut abrir = None;
        let mut excluir = None;
        area_central(ui, "lojas", |ui| {
            ui.add_space(18.0);
            ui.label(RichText::new("Layout Checker").size(32.0).strong().color(TEXTO));
            texto_fraco(ui, "Conferência da geladeira de autosserviço do açougue");
            ui.add_space(10.0);
            if self.banco.lojas.is_empty() {
                cartao(ui, |ui| {
                    ui.label(RichText::new("Nenhuma loja cadastrada").size(19.0).strong());
                    ui.add_space(4.0);
                    texto_fraco(
                        ui,
                        "Toque em \"Importar PDF\" para cadastrar uma loja a partir do layout em PDF, ou em \"+ Nova loja\" para cadastrar os cortes manualmente.",
                    );
                });
            }
            for l in &self.banco.lojas {
                let (feitos, total) = l.contagem();
                let w = ui.available_width();
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 78.0), Sense::click());
                let f = if resp.is_pointer_button_down_on() { CAMPO_ATIVO } else { PAINEL };
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(14), f);
                p.text(
                    egui::pos2(rect.left() + 16.0, rect.top() + 24.0),
                    Align2::LEFT_CENTER,
                    l.titulo(),
                    FontId::proportional(22.0),
                    TEXTO,
                );
                let sub = if total == 0 {
                    "Sem cortes cadastrados".to_string()
                } else {
                    format!("{feitos} de {total} abastecidos")
                };
                p.text(
                    egui::pos2(rect.left() + 16.0, rect.top() + 52.0),
                    Align2::LEFT_CENTER,
                    sub,
                    FontId::proportional(16.0),
                    if total > 0 && feitos == total { VERDE_CLARO } else { TEXTO_FRACO },
                );
                if total > 0 {
                    let barra = egui::Rect::from_min_size(
                        egui::pos2(rect.right() - 160.0, rect.center().y - 3.0),
                        Vec2::new(90.0, 6.0),
                    );
                    p.rect_filled(barra, CornerRadius::same(3), CAMPO);
                    let mut b = barra;
                    b.set_width(90.0 * feitos as f32 / total as f32);
                    p.rect_filled(b, CornerRadius::same(3), VERDE_CLARO);
                }
                if botao_lixeira(ui, rect.shrink2(Vec2::new(4.0, 0.0)), ui.scope_id().with(("excluir_loja", &l.numero))) {
                    excluir = Some(l.numero.clone());
                } else if resp.clicked() {
                    abrir = Some(l.numero.clone());
                }
            }
        });
        if let Some(l) = abrir {
            self.ir(Tela::Conferencia(l));
        }
        if let Some(l) = excluir {
            self.dialogo = Some(Dialogo::ExcluirLoja { loja: l });
        }
    }

    fn tela_conferencia(&mut self, ui: &mut egui::Ui, numero: &str) {
        let Some(loja) = self.banco.loja(numero) else {
            self.ir(Tela::Lojas);
            return;
        };
        let titulo = loja.titulo();
        let (voltar, editar) = cabecalho(ui, Some("Lojas"), &titulo, Some("Editar"));
        if voltar {
            self.ir(Tela::Lojas);
            return;
        }
        if editar {
            self.ir(Tela::Layout(numero.to_string()));
            return;
        }

        if self.teclado.ativo.is_none() {
            egui::Panel::bottom("acoes_conferencia")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 8, bottom: 14 }))
                .show(ui, |ui| {
                    let (resetar, gerar) = dois_botoes(ui, ("Resetar", 2), ("Gerar texto", 1));
                    if resetar {
                        self.dialogo = Some(Dialogo::Resetar { loja: numero.to_string() });
                    }
                    if gerar {
                        if let Some(l) = self.banco.loja(numero) {
                            self.dialogo = Some(Dialogo::Exportar { texto: l.texto_exportacao() });
                        }
                    }
                });
        }

        let mut marcar = None;
        let mut ir_layout = false;
        let mut alternar: Option<String> = None;
        let mut mostrar_todas = false;
        {
            let App { banco, teclado, busca, ordem, .. } = self;
            let loja = banco.loja(numero).unwrap();
            egui::Panel::top("filtros")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 0, bottom: 6 }))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    let (feitos, total) = loja.contagem();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{feitos} de {total} abastecidos")).size(16.0).color(TEXTO_FRACO));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let faltam = total - feitos;
                            let (t, c) = if total > 0 && faltam == 0 {
                                ("Tudo abastecido".to_string(), VERDE_CLARO)
                            } else {
                                (format!("{faltam} ausentes"), VERMELHO)
                            };
                            ui.label(RichText::new(t).size(16.0).color(c));
                        });
                    });
                    barra_progresso(ui, feitos, total);
                    barra_busca(ui, teclado, busca);
                    barra_ordem(ui, ordem);
                });

            area_central(ui, "conferencia", |ui| {
                if loja.cortes.is_empty() {
                    cartao(ui, |ui| {
                        ui.label(RichText::new("Nenhum corte cadastrado").size(19.0).strong());
                        texto_fraco(ui, "Cadastre os cortes desta loja importando o PDF do layout ou manualmente.");
                        ui.add_space(6.0);
                        if botao(ui, "Cadastrar cortes", ui.available_width(), 1) {
                            ir_layout = true;
                        }
                    });
                    return;
                }
                let lista = loja.lista(busca, *ordem);
                if lista.is_empty() {
                    texto_fraco(ui, "Nenhum corte encontrado.");
                }
                let n_ocultas = loja.secoes().iter().filter(|s| loja.secao_oculta(s)).count();
                if n_ocultas > 0 {
                    ui.horizontal(|ui| {
                        let txt = if n_ocultas == 1 {
                            "1 seção oculta (fora do texto)".to_string()
                        } else {
                            format!("{n_ocultas} seções ocultas (fora do texto)")
                        };
                        ui.label(RichText::new(txt).size(15.0).color(TEXTO_FRACO));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let b = egui::Button::new(RichText::new("Mostrar todas").size(15.0).color(DESTAQUE))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE);
                            if ui.add(b).clicked() {
                                mostrar_todas = true;
                            }
                        });
                    });
                }
                for (secao, cortes) in lista {
                    let todos: Vec<_> = loja.cortes.iter().filter(|c| c.secao == secao).collect();
                    let ok = todos.iter().filter(|c| c.ok).count();
                    let oculta = loja.secao_oculta(&secao);
                    if cabecalho_secao(ui, &secao, &format!("{ok}/{}", todos.len()), oculta) {
                        alternar = Some(secao.clone());
                    }
                    if oculta {
                        continue;
                    }
                    for c in cortes {
                        if linha_corte(ui, &c.nome, c.ok) {
                            marcar = Some(c.id);
                        }
                    }
                }
            });
        }
        if ir_layout {
            self.ir(Tela::Layout(numero.to_string()));
        }
        if let Some(id) = marcar {
            if let Some(l) = self.banco.loja_mut(numero) {
                l.marcar(id);
            }
            self.salvar();
        }
        if alternar.is_some() || mostrar_todas {
            if let Some(l) = self.banco.loja_mut(numero) {
                if let Some(s) = &alternar {
                    l.alternar_secao(s);
                }
                if mostrar_todas {
                    l.mostrar_todas();
                }
            }
            self.salvar();
        }
    }

    fn tela_layout(&mut self, ui: &mut egui::Ui, numero: &str) {
        if self.banco.loja(numero).is_none() {
            self.ir(Tela::Lojas);
            return;
        }
        let (voltar, _) = cabecalho(ui, Some("Voltar"), &format!("Layout da Loja {numero}"), None);
        if voltar {
            self.ir(Tela::Conferencia(numero.to_string()));
            return;
        }

        enum Acao2 {
            Nenhuma,
            Importar,
            NovoCorte,
            Renomear,
            ExcluirLoja,
            Editar(u64),
            Excluir(u64, String),
            Secao(String),
        }
        let mut acao = Acao2::Nenhuma;
        {
            let App { banco, teclado, busca, .. } = self;
            let loja = banco.loja(numero).unwrap();
            egui::Panel::top("filtros_layout")
                .resizable(false)
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 0, bottom: 6 }))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    if teclado.ativo.is_none() {
                        let (imp, novo) = dois_botoes(ui, ("Importar PDF", 1), ("+ Novo corte", 0));
                        if imp {
                            acao = Acao2::Importar;
                        }
                        if novo {
                            acao = Acao2::NovoCorte;
                        }
                    }
                    barra_busca(ui, teclado, busca);
                    texto_fraco(
                        ui,
                        &format!(
                            "{} cortes em {} seções. Toque num corte para editar.",
                            loja.cortes.len(),
                            loja.secoes().len()
                        ),
                    );
                });

            area_central(ui, "layout", |ui| {
                for (secao, cortes) in loja.lista(busca, Ordem::Cadastro) {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(secao.to_uppercase()).size(15.0).strong().color(AMARELO));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let b = egui::Button::new(RichText::new("Renomear seção").size(14.0).color(DESTAQUE))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE);
                            if ui.add(b).clicked() {
                                acao = Acao2::Secao(secao.clone());
                            }
                        });
                    });
                    for c in cortes {
                        let (resp, rect) = linha_texto(ui, &c.nome, PAINEL, TEXTO, 14.0, 60.0);
                        if botao_lixeira(ui, rect, ui.scope_id().with(("excluir", c.id))) {
                            acao = Acao2::Excluir(c.id, c.nome.clone());
                        } else if resp.clicked() {
                            acao = Acao2::Editar(c.id);
                        }
                    }
                }
                if loja.cortes.is_empty() {
                    cartao(ui, |ui| {
                        ui.label(RichText::new("Nenhum corte cadastrado").size(19.0).strong());
                        texto_fraco(ui, "Use \"Importar PDF\" para ler o layout ou \"+ Novo corte\" para cadastrar um por um.");
                    });
                }
                ui.add_space(20.0);
                ui.separator();
                ui.add_space(8.0);
                texto_fraco(ui, "Loja");
                let (ren, exc) = dois_botoes(ui, ("Alterar número", 0), ("Excluir loja", 2));
                if ren {
                    acao = Acao2::Renomear;
                }
                if exc {
                    acao = Acao2::ExcluirLoja;
                }
            });
        }

        let n = numero.to_string();
        match acao {
            Acao2::Nenhuma => {}
            Acao2::Importar => self.abrir_navegador(Some(n)),
            Acao2::NovoCorte => {
                let secao = self.banco.loja(&n).and_then(|l| l.secoes().last().cloned()).unwrap_or_default();
                self.dialogo = Some(Dialogo::Corte { loja: n, id: None, nome: String::new(), secao, erro: String::new() });
            }
            Acao2::Renomear => {
                self.dialogo = Some(Dialogo::RenomearLoja { loja: n.clone(), numero: n, erro: String::new() })
            }
            Acao2::ExcluirLoja => self.dialogo = Some(Dialogo::ExcluirLoja { loja: n }),
            Acao2::Editar(id) => {
                if let Some(c) = self.banco.loja(&n).and_then(|l| l.cortes.iter().find(|c| c.id == id)) {
                    self.dialogo = Some(Dialogo::Corte {
                        loja: n.clone(),
                        id: Some(id),
                        nome: c.nome.clone(),
                        secao: c.secao.clone(),
                        erro: String::new(),
                    });
                }
            }
            Acao2::Excluir(id, nome) => self.dialogo = Some(Dialogo::ExcluirCorte { loja: n, id, nome }),
            Acao2::Secao(s) => {
                self.dialogo =
                    Some(Dialogo::RenomearSecao { loja: n, antiga: s.clone(), nova: s, erro: String::new() })
            }
        }
        if self.dialogo.is_some() {
            self.teclado.fechar();
        }
    }

    fn tela_pdf(&mut self, ui: &mut egui::Ui, loja: Option<String>) {
        let (voltar, _) = cabecalho(ui, Some("Voltar"), "Escolher PDF", None);
        if voltar {
            self.voltar();
            return;
        }
        let Some(nav) = self.navegador.as_mut() else {
            self.abrir_navegador(loja);
            return;
        };
        if !nav.permissao {
            nav.permissao = plataforma::tem_permissao_arquivos();
            if nav.permissao {
                nav.itens = arquivos::listar_pasta(&nav.pasta);
            }
        }
        let mut escolhido: Option<ArquivoPdf> = None;
        egui::Panel::top("abas_pdf")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 0, bottom: 6 }))
            .show(ui, |ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                ui.horizontal(|ui| {
                    for (aba, nome) in [(AbaPdf::Recentes, "Recentes"), (AbaPdf::Pastas, "Pastas")] {
                        let ativo = nav.aba == aba;
                        let b = egui::Button::new(RichText::new(nome).size(18.0).color(if ativo { Color32::WHITE } else { TEXTO }))
                            .fill(if ativo { DESTAQUE } else { CAMPO })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(10));
                        if ui.add_sized([w, 44.0], b).clicked() {
                            nav.aba = aba;
                        }
                    }
                });
            });
        area_central(ui, "pdf", |ui| {
            if !nav.permissao {
                cartao(ui, |ui| {
                    ui.label(RichText::new("Permitir acesso aos arquivos").size(19.0).strong());
                    ui.add_space(4.0);
                    texto_fraco(
                        ui,
                        "Para ler o PDF do layout, o app precisa de acesso aos arquivos do celular. Toque no botão abaixo, ative \"Permitir acesso para gerenciar todos os arquivos\" e volte para o app.",
                    );
                    ui.add_space(8.0);
                    if botao(ui, "Permitir acesso", ui.available_width(), 1) {
                        plataforma::pedir_permissao_arquivos();
                    }
                });
                return;
            }
            match nav.aba {
                AbaPdf::Recentes => {
                    if nav.recentes.is_none() {
                        nav.recentes = Some(arquivos::pdfs_recentes(&plataforma::pastas_pdf()));
                    }
                    let lista = nav.recentes.as_ref().unwrap();
                    texto_fraco(ui, "PDFs das pastas Download, Documentos e WhatsApp, do mais novo para o mais antigo.");
                    if lista.is_empty() {
                        cartao(ui, |ui| {
                            ui.label(RichText::new("Nenhum PDF encontrado").size(19.0).strong());
                            texto_fraco(ui, "Baixe o PDF do layout no celular ou procure na aba \"Pastas\".");
                        });
                    }
                    for a in lista {
                        if item_pdf(ui, a) {
                            escolhido = Some(a.clone());
                        }
                    }
                }
                AbaPdf::Pastas => {
                    let raiz = plataforma::pasta_raiz();
                    let rel = nav.pasta.strip_prefix(&raiz).map(|p| p.display().to_string()).unwrap_or_else(|_| nav.pasta.display().to_string());
                    let rel = if rel.is_empty() { "Armazenamento interno".to_string() } else { rel };
                    texto_fraco(ui, &format!("Pasta: {rel}"));
                    let mut ir_para: Option<PathBuf> = None;
                    if nav.pasta != raiz {
                        if let Some(pai) = nav.pasta.parent() {
                            let (r, _) = linha_texto(ui, "‹ Voltar uma pasta", CAMPO, DESTAQUE, 14.0, 14.0);
                            if r.clicked() {
                                ir_para = Some(pai.to_path_buf());
                            }
                        }
                    }
                    match &nav.itens {
                        Err(e) => erro(ui, e),
                        Ok(itens) => {
                            if itens.is_empty() {
                                texto_fraco(ui, "Pasta vazia (sem subpastas ou PDFs).");
                            }
                            for it in itens {
                                match it {
                                    Item::Pasta(p, nome) => {
                                        let (r, rect) = linha_texto(ui, nome, PAINEL, TEXTO, 48.0, 14.0);
                                        icone_pasta(ui.painter(), egui::pos2(rect.left() + 24.0, rect.center().y), AMARELO);
                                        if r.clicked() {
                                            ir_para = Some(p.clone());
                                        }
                                    }
                                    Item::Pdf(a) => {
                                        if item_pdf(ui, a) {
                                            escolhido = Some(a.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(p) = ir_para {
                        nav.itens = arquivos::listar_pasta(&p);
                        nav.pasta = p;
                    }
                }
            }
        });
        if let Some(a) = escolhido {
            self.importar_arquivo(&a, loja);
        }
    }

    fn tela_revisao(&mut self, ui: &mut egui::Ui) {
        if self.revisao.is_none() {
            self.ir(Tela::Lojas);
            return;
        }
        let (voltar, _) = cabecalho(ui, Some("Cancelar"), "Revisar importação", None);
        if voltar {
            self.voltar();
            return;
        }
        let mut salvar = false;
        let mut editar: Option<(usize, usize)> = None;
        let mut remover: Option<(usize, usize)> = None;
        {
            let App { revisao, teclado, banco, .. } = self;
            let r = revisao.as_mut().unwrap();
            if teclado.ativo.is_none() {
                egui::Panel::bottom("acoes_revisao")
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(egui::Frame::new().fill(FUNDO).inner_margin(Margin { left: 20, right: 20, top: 8, bottom: 14 }))
                    .show(ui, |ui| {
                        if botao(ui, "Salvar layout", ui.available_width(), 1) {
                            salvar = true;
                        }
                    });
            }
            area_central(ui, "revisao", |ui| {
                cartao(ui, |ui| {
                    ui.label(RichText::new(&r.arquivo).size(16.0).color(TEXTO_FRACO));
                    ui.label(
                        RichText::new(format!("{} cortes em {} seções", r.imp.total(), r.imp.secoes.len()))
                            .size(20.0)
                            .strong(),
                    );
                    if r.imp.repetidos > 0 {
                        texto_fraco(ui, &format!("{} posições repetidas no layout foram agrupadas.", r.imp.repetidos));
                    }
                    ui.add_space(8.0);
                    if let Some(l) = &r.loja_fixa {
                        ui.label(RichText::new(format!("Loja {l}")).size(18.0).strong());
                    } else {
                        texto_fraco(ui, "Número da loja");
                        if campo(ui, teclado, CampoId::Campo1, &mut r.loja, "Ex.: 01", TipoTeclado::Numero) {
                            if let Some(n) = normalizar_loja(&r.loja) {
                                r.loja = n;
                            }
                        }
                    }
                    if let Some(n) = normalizar_loja(&r.loja) {
                        if banco.loja(&n).map(|l| !l.cortes.is_empty()).unwrap_or(false) {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "Atenção: os cortes atuais da Loja {n} serão substituídos por esta lista."
                                ))
                                .size(15.0)
                                .color(AMARELO),
                            );
                        }
                    }
                });
                texto_fraco(ui, "Confira a lista. Toque num corte para corrigir o nome ou na lixeira para remover.");
                for (si, s) in r.imp.secoes.iter().enumerate() {
                    titulo_secao(ui, &s.nome, &s.cortes.len().to_string());
                    for (ci, c) in s.cortes.iter().enumerate() {
                        let (resp, rect) = linha_texto(ui, c, PAINEL, TEXTO, 14.0, 60.0);
                        if botao_lixeira(ui, rect, ui.scope_id().with(("rev", si, ci))) {
                            remover = Some((si, ci));
                        } else if resp.clicked() {
                            editar = Some((si, ci));
                        }
                    }
                }
            });
        }

        if let Some((si, ci)) = remover {
            let r = self.revisao.as_mut().unwrap();
            r.imp.secoes[si].cortes.remove(ci);
            if r.imp.secoes[si].cortes.is_empty() {
                r.imp.secoes.remove(si);
            }
        }
        if let Some((si, ci)) = editar {
            let nome = self.revisao.as_ref().unwrap().imp.secoes[si].cortes[ci].clone();
            self.teclado.fechar();
            self.dialogo = Some(Dialogo::ItemRevisao { secao: si, item: ci, nome, erro: String::new() });
        }
        if salvar {
            let r = self.revisao.as_ref().unwrap();
            let Some(n) = normalizar_loja(&r.loja) else {
                self.dialogo = Some(Dialogo::Mensagem {
                    titulo: "Número da loja".into(),
                    texto: "Digite o número da loja antes de salvar.".into(),
                });
                return;
            };
            if r.imp.total() == 0 {
                self.dialogo = Some(Dialogo::Mensagem {
                    titulo: "Lista vazia".into(),
                    texto: "Não há cortes para salvar.".into(),
                });
                return;
            }
            let imp = r.imp.clone();
            if self.banco.loja(&n).is_none() {
                let _ = self.banco.adicionar_loja(&n);
            }
            match self.banco.aplicar_importacao(&n, &imp) {
                Ok(()) => {
                    self.salvar();
                    self.revisao = None;
                    self.navegador = None;
                    self.avisar(&format!("Layout da Loja {n} salvo: {} cortes.", imp.total()));
                    self.ir(Tela::Conferencia(n));
                }
                Err(e) => self.avisar(&e),
            }
        }
    }

    // ------------------------------------------------------------------ Diálogos

    /// Desenha o diálogo. Devolve `false` para fechá-lo.
    fn desenhar_dialogo(&mut self, ui: &mut egui::Ui, d: &mut Dialogo) -> bool {
        let titulo = match d {
            Dialogo::NovaLoja { .. } => "Nova loja",
            Dialogo::RenomearLoja { .. } => "Número da loja",
            Dialogo::ExcluirLoja { .. } => "Excluir loja",
            Dialogo::Corte { id: None, .. } => "Novo corte",
            Dialogo::Corte { .. } => "Editar corte",
            Dialogo::ExcluirCorte { .. } => "Excluir corte",
            Dialogo::RenomearSecao { .. } => "Renomear seção",
            Dialogo::Resetar { .. } => "Resetar conferência",
            Dialogo::Exportar { .. } => "Texto da conferência",
            Dialogo::ItemRevisao { .. } => "Corrigir nome",
            Dialogo::Mensagem { titulo, .. } => titulo.as_str(),
        }
        .to_string();
        let (voltar, _) = cabecalho(ui, Some("Voltar"), &titulo, None);
        if voltar {
            self.teclado.fechar();
            return false;
        }

        let mut manter = true;
        let mut fechar_e_salvar = false;
        let mut excluir_corte: Option<(String, u64, String)> = None;
        let App { banco, teclado, revisao, .. } = self;
        let mut copiar: Option<String> = None;
        let mut compartilhar: Option<String> = None;
        let mut proxima_tela: Option<Tela> = None;
        let mut aviso: Option<String> = None;

        area_central(ui, "dialogo", |ui| {
            ui.add_space(6.0);
            match d {
                Dialogo::NovaLoja { numero, erro: e } => {
                    texto_fraco(ui, "Número da loja");
                    let ok = campo(ui, teclado, CampoId::Campo1, numero, "Ex.: 01", TipoTeclado::Numero);
                    erro(ui, e);
                    ui.add_space(6.0);
                    let (cancelar, criar) = dois_botoes(ui, ("Cancelar", 0), ("Criar loja", 1));
                    if cancelar {
                        manter = false;
                    }
                    if criar || ok {
                        match banco.adicionar_loja(numero) {
                            Ok(n) => {
                                fechar_e_salvar = true;
                                proxima_tela = Some(Tela::Layout(n));
                            }
                            Err(x) => *e = x,
                        }
                    }
                }
                Dialogo::RenomearLoja { loja, numero, erro: e } => {
                    texto_fraco(ui, "Novo número da loja");
                    let ok = campo(ui, teclado, CampoId::Campo1, numero, "Ex.: 01", TipoTeclado::Numero);
                    erro(ui, e);
                    ui.add_space(6.0);
                    let (cancelar, salvar) = dois_botoes(ui, ("Cancelar", 0), ("Salvar", 1));
                    if cancelar {
                        manter = false;
                    }
                    if salvar || ok {
                        match banco.renomear_loja(loja, numero) {
                            Ok(n) => {
                                fechar_e_salvar = true;
                                proxima_tela = Some(Tela::Layout(n));
                            }
                            Err(x) => *e = x,
                        }
                    }
                }
                Dialogo::ExcluirLoja { loja } => {
                    cartao(ui, |ui| {
                        ui.label(RichText::new(format!("Excluir a Loja {loja}?")).size(20.0).strong());
                        texto_fraco(ui, "Todos os cortes cadastrados desta loja serão apagados. Esta ação não pode ser desfeita.");
                    });
                    let (cancelar, excluir) = dois_botoes(ui, ("Cancelar", 0), ("Excluir", 2));
                    if cancelar {
                        manter = false;
                    }
                    if excluir {
                        banco.remover_loja(loja);
                        fechar_e_salvar = true;
                        proxima_tela = Some(Tela::Lojas);
                        aviso = Some(format!("Loja {loja} excluída."));
                    }
                }
                Dialogo::Corte { loja, id, nome, secao, erro: e } => {
                    texto_fraco(ui, "Nome do corte");
                    let ok1 = campo(ui, teclado, CampoId::Campo1, nome, "Ex.: Picanha Bovino Bandeja Kg", TipoTeclado::Texto);
                    if ok1 && secao.is_empty() {
                        teclado.ativo = Some(CampoId::Campo2);
                        teclado.tipo = Some(TipoTeclado::Texto);
                    }
                    ui.add_space(4.0);
                    texto_fraco(ui, "Seção");
                    campo(ui, teclado, CampoId::Campo2, secao, "Ex.: Churrasco", TipoTeclado::Texto);
                    let secoes = banco.loja(loja).map(|l| l.secoes()).unwrap_or_default();
                    if !secoes.is_empty() && teclado.ativo.is_none() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for s in &secoes {
                                let sel = chave(s) == chave(secao);
                                let b = egui::Button::new(
                                    RichText::new(s).size(15.0).color(if sel { Color32::WHITE } else { TEXTO }),
                                )
                                .fill(if sel { DESTAQUE } else { CAMPO })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(16));
                                if ui.add(b.min_size(Vec2::new(0.0, 34.0))).clicked() {
                                    *secao = s.clone();
                                }
                            }
                        });
                    }
                    erro(ui, e);
                    ui.add_space(6.0);
                    if teclado.ativo.is_none() {
                        let (cancelar, salvar) = dois_botoes(ui, ("Cancelar", 0), ("Salvar", 1));
                        if cancelar {
                            manter = false;
                        }
                        if salvar {
                            let r = match id {
                                None => banco.adicionar_corte(loja, nome, secao),
                                Some(id) => match banco.loja_mut(loja) {
                                    Some(l) => l.editar_corte(*id, nome, secao),
                                    None => Err("Loja não encontrada.".into()),
                                },
                            };
                            match r {
                                Ok(()) => {
                                    fechar_e_salvar = true;
                                    aviso = Some(if id.is_none() { "Corte cadastrado." } else { "Corte atualizado." }.into());
                                }
                                Err(x) => *e = x,
                            }
                        }
                        if let Some(id) = id {
                            ui.add_space(10.0);
                            if botao(ui, "Excluir este corte", ui.available_width(), 2) {
                                excluir_corte = Some((loja.clone(), *id, nome.clone()));
                            }
                        }
                    }
                }
                Dialogo::ExcluirCorte { loja, id, nome } => {
                    cartao(ui, |ui| {
                        ui.label(RichText::new("Excluir este corte?").size(20.0).strong());
                        ui.label(RichText::new(nome.as_str()).size(18.0));
                    });
                    let (cancelar, excluir) = dois_botoes(ui, ("Cancelar", 0), ("Excluir", 2));
                    if cancelar {
                        manter = false;
                    }
                    if excluir {
                        if let Some(l) = banco.loja_mut(loja) {
                            l.remover_corte(*id);
                        }
                        fechar_e_salvar = true;
                        aviso = Some("Corte excluído.".into());
                    }
                }
                Dialogo::RenomearSecao { loja, antiga, nova, erro: e } => {
                    texto_fraco(ui, &format!("Novo nome para a seção \"{antiga}\""));
                    let ok = campo(ui, teclado, CampoId::Campo1, nova, "Nome da seção", TipoTeclado::Texto);
                    texto_fraco(ui, "Se usar o nome de outra seção existente, as duas serão juntadas.");
                    erro(ui, e);
                    ui.add_space(6.0);
                    let (cancelar, salvar) = dois_botoes(ui, ("Cancelar", 0), ("Salvar", 1));
                    if cancelar {
                        manter = false;
                    }
                    if salvar || ok {
                        match banco.loja_mut(loja).map(|l| l.renomear_secao(antiga, nova)) {
                            Some(Ok(())) => fechar_e_salvar = true,
                            Some(Err(x)) => *e = x,
                            None => manter = false,
                        }
                    }
                }
                Dialogo::Resetar { loja } => {
                    cartao(ui, |ui| {
                        ui.label(RichText::new("Começar uma nova conferência?").size(20.0).strong());
                        texto_fraco(ui, &format!("Todas as marcações da Loja {loja} serão apagadas."));
                    });
                    let (cancelar, resetar) = dois_botoes(ui, ("Cancelar", 0), ("Resetar", 2));
                    if cancelar {
                        manter = false;
                    }
                    if resetar {
                        if let Some(l) = banco.loja_mut(loja) {
                            l.resetar();
                        }
                        fechar_e_salvar = true;
                        aviso = Some("Conferência resetada.".into());
                    }
                }
                Dialogo::Exportar { texto } => {
                    egui::Frame::new()
                        .fill(PAINEL)
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(texto.as_str()).size(17.0).color(TEXTO));
                        });
                    ui.add_space(6.0);
                    if plataforma::pode_compartilhar() {
                        let (c, s) = dois_botoes(ui, ("Copiar", 1), ("Compartilhar", 0));
                        if c {
                            copiar = Some(texto.clone());
                        }
                        if s {
                            compartilhar = Some(texto.clone());
                        }
                    } else if botao(ui, "Copiar", ui.available_width(), 1) {
                        copiar = Some(texto.clone());
                    }
                    if botao(ui, "Fechar", ui.available_width(), 0) {
                        manter = false;
                    }
                }
                Dialogo::ItemRevisao { secao, item, nome, erro: e } => {
                    texto_fraco(ui, "Nome do corte");
                    let ok = campo(ui, teclado, CampoId::Campo1, nome, "Nome do corte", TipoTeclado::Texto);
                    erro(ui, e);
                    ui.add_space(6.0);
                    let (cancelar, salvar) = dois_botoes(ui, ("Cancelar", 0), ("Salvar", 1));
                    if cancelar {
                        manter = false;
                    }
                    if salvar || ok {
                        let novo = limpar_nome(nome);
                        if let Some(r) = revisao.as_mut() {
                            let repetido = r.imp.secoes.iter().enumerate().any(|(si, s)| {
                                s.cortes.iter().enumerate().any(|(ci, c)| (si, ci) != (*secao, *item) && chave(c) == chave(&novo))
                            });
                            if novo.is_empty() {
                                *e = "Digite o nome do corte.".into();
                            } else if repetido {
                                *e = format!("\"{novo}\" já está na lista.");
                            } else {
                                if let Some(c) = r.imp.secoes.get_mut(*secao).and_then(|s| s.cortes.get_mut(*item)) {
                                    *c = novo;
                                }
                                manter = false;
                            }
                        }
                    }
                }
                Dialogo::Mensagem { texto, .. } => {
                    cartao(ui, |ui| {
                        ui.label(RichText::new(texto.as_str()).size(18.0));
                    });
                    if botao(ui, "OK", ui.available_width(), 1) {
                        manter = false;
                    }
                }
            }
        });

        if let Some(t) = copiar {
            if plataforma::copiar(ui.ctx(), &t) {
                self.avisar("Texto copiado. É só colar no WhatsApp ou e-mail.");
            } else {
                self.avisar("Não foi possível copiar o texto.");
            }
        }
        if let Some(t) = compartilhar {
            if !plataforma::compartilhar(&t) {
                self.avisar("Não foi possível abrir o compartilhamento.");
            }
        }
        if let Some((loja, id, nome)) = excluir_corte {
            self.teclado.fechar();
            self.dialogo = Some(Dialogo::ExcluirCorte { loja, id, nome });
            return false;
        }
        if fechar_e_salvar {
            self.salvar();
            manter = false;
        }
        if let Some(t) = proxima_tela {
            self.ir(t);
        }
        if let Some(a) = aviso {
            self.avisar(&a);
        }
        if !manter {
            self.teclado.fechar();
        }
        manter
    }

    fn desenhar_aviso(&mut self, ctx: &egui::Context) {
        let Some((texto, inicio)) = self.aviso.clone() else { return };
        let agora = ctx.input(|i| i.time);
        let inicio = if inicio < 0.0 {
            self.aviso = Some((texto.clone(), agora));
            agora
        } else {
            inicio
        };
        if agora - inicio > 2.8 {
            self.aviso = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        egui::Area::new(egui::Id::unique("aviso"))
            .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -90.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x30, 0x34, 0x3e))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.set_max_width(ctx.content_rect().width() - 60.0);
                        ui.label(RichText::new(texto).size(16.0).color(TEXTO));
                    });
            });
    }
}

fn barra_busca(ui: &mut egui::Ui, t: &mut Teclado, busca: &mut String) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tem = !busca.is_empty();
        let w = ui.available_width() - if tem { 58.0 } else { 0.0 };
        ui.allocate_ui(Vec2::new(w, 50.0), |ui| {
            campo(ui, t, CampoId::Busca, busca, "Pesquisar corte", TipoTeclado::Texto);
        });
        if tem {
            let b = egui::Button::new(RichText::new("×").size(20.0).color(TEXTO))
                .fill(CAMPO)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(10));
            if ui.add_sized([50.0, 50.0], b).clicked() {
                busca.clear();
            }
        }
    });
}

fn barra_ordem(ui: &mut egui::Ui, ordem: &mut Ordem) {
    let w = (ui.available_width() - 16.0) / 3.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (o, nome) in [(Ordem::AZ, "A–Z"), (Ordem::ZA, "Z–A"), (Ordem::Cadastro, "Redefinir")] {
            let ativo = *ordem == o && o != Ordem::Cadastro;
            let b = egui::Button::new(RichText::new(nome).size(17.0).color(if ativo { Color32::WHITE } else { TEXTO }))
                .fill(if ativo { DESTAQUE } else { CAMPO })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(10));
            if ui.add_sized([w, 40.0], b).clicked() {
                *ordem = o;
            }
        }
    });
}

fn item_pdf(ui: &mut egui::Ui, a: &ArquivoPdf) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 66.0), Sense::click());
    let f = if resp.is_pointer_button_down_on() { CAMPO_ATIVO } else { PAINEL };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(12), f);
    let icone = egui::Rect::from_center_size(egui::pos2(rect.left() + 30.0, rect.center().y), Vec2::new(34.0, 40.0));
    p.rect_filled(icone, CornerRadius::same(5), VERMELHO);
    p.text(icone.center(), Align2::CENTER_CENTER, "PDF", FontId::proportional(12.0), Color32::WHITE);
    let area = egui::Rect::from_min_max(egui::pos2(rect.left() + 58.0, rect.top()), egui::pos2(rect.right() - 10.0, rect.bottom()));
    let pc = p.with_clip_rect(area);
    pc.text(
        egui::pos2(area.left(), rect.top() + 22.0),
        Align2::LEFT_CENTER,
        &a.nome,
        FontId::proportional(17.0),
        TEXTO,
    );
    let sub = format!("{}  ·  {}", a.pasta, arquivos::formatar_data(a.modificado));
    pc.text(
        egui::pos2(area.left(), rect.top() + 46.0),
        Align2::LEFT_CENTER,
        sub,
        FontId::proportional(14.0),
        TEXTO_FRACO,
    );
    resp.clicked()
}
