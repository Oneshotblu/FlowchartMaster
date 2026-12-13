//! Built-in templates / sample diagrams.

use crate::model::*;

pub struct Template {
    pub key: &'static str,
    pub en: &'static str,
    pub it: &'static str,
}

pub const TEMPLATES: [Template; 10] = [
    Template { key: "org_corporate", en: "Corporate org chart", it: "Organigramma aziendale" },
    Template { key: "org_industrial", en: "Industrial plant organisation", it: "Organizzazione stabilimento" },
    Template { key: "org_matrix", en: "Matrix organisation", it: "Organizzazione a matrice" },
    Template { key: "flow_process", en: "Process flowchart", it: "Diagramma di flusso di processo" },
    Template { key: "flow_approval", en: "Approval process (swimlanes)", it: "Processo di approvazione (corsie)" },
    Template { key: "decision_tree", en: "Decision tree", it: "Albero decisionale" },
    Template { key: "architecture", en: "System architecture", it: "Architettura di sistema" },
    Template { key: "logistics", en: "Production & logistics workflow", it: "Flusso produzione e logistica" },
    Template { key: "raci", en: "Responsibility matrix (RACI)", it: "Matrice delle responsabilità (RACI)" },
    Template { key: "project_org", en: "Project organisation", it: "Organizzazione di progetto" },
];

pub fn template_name(t: &Template) -> &'static str {
    if crate::i18n::is_italian() {
        t.it
    } else {
        t.en
    }
}

struct B {
    d: Diagram,
    it: bool,
}

impl B {
    fn new(name: &str, kind: DiagramKind) -> Self {
        B { d: Diagram::new(name, kind), it: crate::i18n::is_italian() }
    }
    fn s<'a>(&self, en: &'a str, it: &'a str) -> &'a str {
        if self.it {
            it
        } else {
            en
        }
    }
    fn pos(&mut self, title: &str, name: &str, dept: &str, status: PositionStatus, icon: Option<&str>) -> Id {
        let org = OrgData {
            title: title.into(),
            name: name.into(),
            department: dept.into(),
            status,
            contact: String::new(),
            ..Default::default()
        };
        let n = Node { shape: ShapeKind::OrgCard, w: 190.0, h: 76.0, org: Some(org), icon: icon.map(|s| s.to_string()), ..Default::default() };
        self.d.add_node(n)
    }
    fn report(&mut self, from: Id, to: Id) {
        self.d.add_edge(Edge { from, to, kind: EdgeKind::Hierarchy, end_arrow: ArrowKind::None, ..Default::default() });
    }
    fn dotted(&mut self, from: Id, to: Id) {
        self.d.add_edge(Edge {
            from,
            to,
            kind: EdgeKind::Functional,
            dash: Dash::Dashed,
            end_arrow: ArrowKind::None,
            routing: Routing::Orthogonal,
            ..Default::default()
        });
    }
    fn block(&mut self, shape: ShapeKind, text: &str, x: f32, y: f32, w: f32, h: f32) -> Id {
        self.d.add_node(Node { shape, text: text.into(), x, y, w, h, ..Default::default() })
    }
    fn flow(&mut self, from: Id, to: Id, label: &str) -> Id {
        self.d.add_edge(Edge { from, to, label: label.into(), kind: EdgeKind::Flow, ..Default::default() })
    }
    fn finish(mut self, theme: &str) -> Diagram {
        self.d.sync_managers();
        crate::theme::apply_theme(&mut self.d, theme);
        self.d
    }
}

pub fn build(key: &str) -> Diagram {
    match key {
        "org_corporate" => org_corporate(),
        "org_industrial" => org_industrial(),
        "org_matrix" => org_matrix(),
        "flow_process" => flow_process(),
        "flow_approval" => flow_approval(),
        "decision_tree" => decision_tree(),
        "architecture" => architecture(),
        "logistics" => logistics(),
        "raci" => raci(),
        "project_org" => project_org(),
        _ => Diagram::new("Diagram", DiagramKind::Generic),
    }
}

fn org_corporate() -> Diagram {
    let mut b = B::new("", DiagramKind::OrgChart);
    b.d.name = b.s("Corporate org chart", "Organigramma aziendale").into();
    use PositionStatus::*;
    let ceo = b.pos(b.s("Chief Executive Officer", "Amministratore Delegato"), "Laura Bianchi", b.s("Board", "Direzione"), Occupied, Some("manager"));
    let asst = b.pos(b.s("Executive Assistant", "Assistente di Direzione"), "Paolo Neri", b.s("Board", "Direzione"), Occupied, None);
    let cfo = b.pos(b.s("Finance Director", "Direttore Amministrativo"), "Marco Rossi", b.s("Finance", "Amministrazione"), Occupied, Some("euro"));
    let coo = b.pos(b.s("Operations Director", "Direttore Operations"), "Giulia Verdi", b.s("Operations", "Operations"), Occupied, Some("gear"));
    let cso = b.pos(b.s("Sales Director", "Direttore Commerciale"), "Andrea Russo", b.s("Sales", "Commerciale"), Occupied, Some("chart"));
    let hr = b.pos(b.s("HR Manager", "Responsabile Risorse Umane"), "", b.s("Human Resources", "Risorse Umane"), Vacant, Some("team"));
    let acc = b.pos(b.s("Accounting", "Contabilità"), "Sara Gallo", b.s("Finance", "Amministrazione"), Occupied, None);
    let ctrl = b.pos(b.s("Controlling", "Controllo di gestione"), "Luca Conti", b.s("Finance", "Amministrazione"), Temporary, None);
    let prod = b.pos(b.s("Production Manager", "Responsabile Produzione"), "Davide Ferri", b.s("Operations", "Operations"), Occupied, Some("factory"));
    let log = b.pos(b.s("Logistics Manager", "Responsabile Logistica"), "Elena Costa", b.s("Operations", "Operations"), Occupied, Some("truck"));
    let qa = b.pos(b.s("Quality Manager", "Responsabile Qualità"), "Fabio Moretti", b.s("Quality", "Qualità"), Occupied, Some("check"));
    let it_ = b.pos(b.s("Domestic Sales", "Vendite Italia"), "Chiara Greco", b.s("Sales", "Commerciale"), Occupied, None);
    let exp = b.pos(b.s("Export Sales", "Vendite Estero"), "Roberto Marino", b.s("Sales", "Commerciale"), Occupied, Some("globe"));
    for (p, c) in [(ceo, cfo), (ceo, coo), (ceo, cso), (ceo, hr), (cfo, acc), (cfo, ctrl), (coo, prod), (coo, log), (coo, qa), (cso, it_), (cso, exp)] {
        b.report(p, c);
    }
    // assistant: a staff position drawn beside the CEO
    b.report(ceo, asst);
    if let Some(n) = b.d.node_mut(asst) {
        n.w = 170.0;
        n.h = 62.0;
        n.org.as_mut().unwrap().assistant = true;
    }
    // dotted line: quality also reports functionally to the CEO
    b.dotted(ceo, qa);
    let mut d = b.finish("corporate");
    d.layout.algo = LayoutAlgo::TreeBalanced;
    crate::layout::tree_layout(&mut d, false, None);
    for e in d.edges.iter_mut() {
        if e.kind == EdgeKind::Functional {
            e.color = [214, 39, 40, 255];
            e.label = if crate::i18n::is_italian() { "funzionale".into() } else { "functional".into() };
        }
    }
    d
}

fn org_industrial() -> Diagram {
    let mut b = B::new("", DiagramKind::OrgChart);
    b.d.name = b.s("Plant organisation", "Organizzazione stabilimento").into();
    use PositionStatus::*;
    let pm = b.pos(b.s("Plant Manager", "Direttore di Stabilimento"), "Giorgio Fontana", b.s("Plant", "Stabilimento"), Occupied, Some("factory"));
    let pr = b.pos(b.s("Production Manager", "Responsabile Produzione"), "Matteo Riva", b.s("Production", "Produzione"), Occupied, None);
    let mt = b.pos(b.s("Maintenance Manager", "Responsabile Manutenzione"), "Stefano Villa", b.s("Maintenance", "Manutenzione"), Occupied, Some("wrench"));
    let hs = b.pos(b.s("Health & Safety", "Sicurezza (RSPP)"), "Anna Leone", b.s("Safety", "Sicurezza"), Occupied, Some("warning"));
    let wh = b.pos(b.s("Warehouse Manager", "Responsabile Magazzino"), "", b.s("Logistics", "Logistica"), Vacant, Some("package"));
    let mut shifts = Vec::new();
    for (i, n) in ["Luigi Sala", "Franco Bruno", "Nadia Ricci"].iter().enumerate() {
        let t = format!("{} {}", b.s("Shift Leader", "Capoturno"), ["A", "B", "C"][i]);
        shifts.push(b.pos(&t, n, b.s("Production", "Produzione"), Occupied, None));
    }
    let mech = b.pos(b.s("Mechanical Team", "Squadra Meccanica"), "", b.s("Maintenance", "Manutenzione"), Occupied, Some("team"));
    let elec = b.pos(b.s("Electrical Team", "Squadra Elettrica"), "", b.s("Maintenance", "Manutenzione"), Occupied, Some("team"));
    let rec = b.pos(b.s("Goods Receipt", "Accettazione Merci"), "Pietro Gatti", b.s("Logistics", "Logistica"), Occupied, None);
    let shp = b.pos(b.s("Shipping", "Spedizioni"), "Irene Lombardi", b.s("Logistics", "Logistica"), Occupied, Some("truck"));
    for c in [pr, mt, hs, wh] {
        b.report(pm, c);
    }
    for s in &shifts {
        b.report(pr, *s);
    }
    b.report(mt, mech);
    b.report(mt, elec);
    b.report(wh, rec);
    b.report(wh, shp);
    let mut d = b.finish("industrial");
    d.layout.algo = LayoutAlgo::TreeCompact;
    crate::layout::tree_layout(&mut d, true, None);
    d
}

fn org_matrix() -> Diagram {
    let mut b = B::new("", DiagramKind::OrgChart);
    b.d.name = b.s("Matrix organisation", "Organizzazione a matrice").into();
    use PositionStatus::*;
    let gm = b.pos(b.s("General Manager", "Direttore Generale"), "Silvia Marchetti", "", Occupied, Some("manager"));
    let eng = b.pos(b.s("Engineering", "Ingegneria"), "Carlo Barbieri", b.s("Engineering", "Ingegneria"), Occupied, None);
    let prd = b.pos(b.s("Production", "Produzione"), "Monica Testa", b.s("Production", "Produzione"), Occupied, None);
    let pur = b.pos(b.s("Purchasing", "Acquisti"), "Ivan Caruso", b.s("Purchasing", "Acquisti"), Occupied, None);
    let pa = b.pos(b.s("Project Manager – Alpha", "Project Manager – Alfa"), "Teresa Bassi", b.s("Projects", "Progetti"), Occupied, Some("flag"));
    let pb = b.pos(b.s("Project Manager – Beta", "Project Manager – Beta"), "Ugo Pellegrini", b.s("Projects", "Progetti"), Occupied, Some("flag"));
    for c in [eng, prd, pur, pa, pb] {
        b.report(gm, c);
    }
    for f in [eng, prd, pur] {
        for p in [pa, pb] {
            b.dotted(p, f);
        }
    }
    let mut d = b.finish("departments");
    crate::layout::tree_layout(&mut d, false, None);
    d
}

fn project_org() -> Diagram {
    let mut b = B::new("", DiagramKind::OrgChart);
    b.d.name = b.s("Project organisation", "Organizzazione di progetto").into();
    use PositionStatus::*;
    let sp = b.pos(b.s("Project Sponsor", "Sponsor di progetto"), "Laura Bianchi", "", Occupied, Some("star"));
    let pm = b.pos("Project Manager", "Teresa Bassi", "", Occupied, Some("flag"));
    let pmo = b.pos("PMO", "Ugo Pellegrini", "", Temporary, Some("chart"));
    let teams = [("Design", "Progettazione"), ("Procurement", "Approvvigionamento"), ("Installation", "Installazione"), ("Testing", "Collaudo")];
    b.report(sp, pm);
    b.report(pm, pmo);
    for (en, it) in teams {
        let t = b.pos(&format!("Team {}", b.s(en, it)), "", "", Occupied, Some("team"));
        b.report(pm, t);
    }
    let mut d = b.finish("modern");
    crate::layout::tree_layout(&mut d, false, None);
    d
}

fn flow_process() -> Diagram {
    let mut b = B::new("", DiagramKind::Flowchart);
    b.d.name = b.s("Order process", "Processo ordine").into();
    let s = b.block(ShapeKind::Terminal, b.s("Order received", "Ordine ricevuto"), 0.0, 0.0, 170.0, 50.0);
    let c = b.block(ShapeKind::Rect, b.s("Check availability", "Verifica disponibilità"), 0.0, 100.0, 170.0, 60.0);
    let q = b.block(ShapeKind::Diamond, b.s("In stock?", "Disponibile?"), 0.0, 200.0, 170.0, 90.0);
    let p = b.block(ShapeKind::Rect, b.s("Prepare shipment", "Prepara spedizione"), -150.0, 340.0, 170.0, 60.0);
    let o = b.block(ShapeKind::Parallelogram, b.s("Purchase order to supplier", "Ordine al fornitore"), 150.0, 340.0, 190.0, 60.0);
    let db = b.block(ShapeKind::Database, b.s("ERP", "Gestionale"), 400.0, 330.0, 110.0, 80.0);
    let doc = b.block(ShapeKind::Document, b.s("Delivery note", "DDT"), -150.0, 440.0, 170.0, 70.0);
    let e = b.block(ShapeKind::Terminal, b.s("Order shipped", "Ordine spedito"), -150.0, 560.0, 170.0, 50.0);
    b.flow(s, c, "");
    b.flow(c, q, "");
    b.flow(q, p, b.s("yes", "sì"));
    b.flow(q, o, "no");
    b.flow(o, db, "");
    b.flow(p, doc, "");
    b.flow(doc, e, "");
    let ret = b.flow(o, c, b.s("goods arrived", "merce arrivata"));
    let mut d = b.finish("modern");
    if let Some(e) = d.edge_mut(ret) {
        e.from_side = Side::Top;
        e.to_side = Side::Right;
    }
    d.layout.algo = LayoutAlgo::Layered;
    d
}

fn flow_approval() -> Diagram {
    let mut b = B::new("", DiagramKind::Swimlane);
    b.d.name = b.s("Purchase approval", "Approvazione acquisti").into();
    let lanes = [b.s("Requester", "Richiedente"), b.s("Manager", "Responsabile"), b.s("Purchasing", "Ufficio Acquisti")];
    let lw = 240.0;
    for (i, l) in lanes.iter().enumerate() {
        b.block(ShapeKind::Swimlane, l, i as f32 * lw, 0.0, lw, 560.0);
    }
    let cx = |i: usize| i as f32 * lw + (lw - 170.0) * 0.5;
    let a = b.block(ShapeKind::Terminal, b.s("Need identified", "Esigenza"), cx(0), 50.0, 170.0, 46.0);
    let r = b.block(ShapeKind::Document, b.s("Purchase request", "Richiesta di acquisto"), cx(0), 130.0, 170.0, 64.0);
    let ap = b.block(ShapeKind::Diamond, b.s("Approved?", "Approvata?"), cx(1), 220.0, 170.0, 90.0);
    let rej = b.block(ShapeKind::Rounded, b.s("Notify rejection", "Notifica rifiuto"), cx(0), 330.0, 170.0, 56.0);
    let po = b.block(ShapeKind::Rect, b.s("Issue purchase order", "Emetti ordine"), cx(2), 330.0, 170.0, 56.0);
    let end = b.block(ShapeKind::Terminal, b.s("Order sent", "Ordine inviato"), cx(2), 450.0, 170.0, 46.0);
    b.flow(a, r, "");
    b.flow(r, ap, "");
    b.flow(ap, rej, "no");
    b.flow(ap, po, b.s("yes", "sì"));
    b.flow(po, end, "");
    let mut d = b.finish("corporate");
    d.layout.algo = LayoutAlgo::Layered;
    d
}

fn decision_tree() -> Diagram {
    let mut b = B::new("", DiagramKind::Flowchart);
    b.d.name = b.s("Decision tree", "Albero decisionale").into();
    let q1 = b.block(ShapeKind::Diamond, b.s("Defect found?", "Difetto rilevato?"), 0.0, 0.0, 170.0, 90.0);
    let q2 = b.block(ShapeKind::Diamond, b.s("Critical?", "Critico?"), 0.0, 0.0, 170.0, 90.0);
    let ok = b.block(ShapeKind::Terminal, b.s("Release batch", "Rilascia lotto"), 0.0, 0.0, 150.0, 46.0);
    let q3 = b.block(ShapeKind::Diamond, b.s("Reworkable?", "Rilavorabile?"), 0.0, 0.0, 170.0, 90.0);
    let stop = b.block(ShapeKind::Rect, b.s("Stop line & notify QA", "Ferma linea e avvisa Qualità"), 0.0, 0.0, 170.0, 60.0);
    let rw = b.block(ShapeKind::Rect, b.s("Rework", "Rilavorazione"), 0.0, 0.0, 150.0, 50.0);
    let scrap = b.block(ShapeKind::Rect, b.s("Scrap", "Scarto"), 0.0, 0.0, 150.0, 50.0);
    b.flow(q1, q2, b.s("yes", "sì"));
    b.flow(q1, ok, "no");
    b.flow(q2, stop, b.s("yes", "sì"));
    b.flow(q2, q3, "no");
    b.flow(q3, rw, b.s("yes", "sì"));
    b.flow(q3, scrap, "no");
    let mut d = b.finish("technical");
    d.layout.algo = LayoutAlgo::TreeBalanced;
    crate::layout::tree_layout(&mut d, false, None);
    d
}

fn architecture() -> Diagram {
    let mut b = B::new("", DiagramKind::Block);
    b.d.name = b.s("System architecture", "Architettura di sistema").into();
    b.block(ShapeKind::Container, b.s("Data centre", "Data center"), 230.0, -40.0, 520.0, 420.0);
    let users = b.block(ShapeKind::Rounded, b.s("Users (browser)", "Utenti (browser)"), 0.0, 120.0, 160.0, 60.0);
    let lb = b.block(ShapeKind::Hexagon, b.s("Load balancer", "Bilanciatore"), 270.0, 120.0, 150.0, 60.0);
    let app1 = b.block(ShapeKind::Rect, "App server 1", 490.0, 40.0, 150.0, 56.0);
    let app2 = b.block(ShapeKind::Rect, "App server 2", 490.0, 200.0, 150.0, 56.0);
    let db = b.block(ShapeKind::Database, "Database", 500.0, 300.0, 130.0, 70.0);
    let erp = b.block(ShapeKind::Subroutine, "ERP", 820.0, 120.0, 140.0, 60.0);
    for (i, n) in [users, lb, app1, app2, db, erp].iter().enumerate() {
        if let Some(nd) = b.d.node_mut(*n) {
            nd.icon = Some(["person", "gear", "computer", "computer", "database", "package"][i].into());
        }
    }
    b.flow(users, lb, "HTTPS");
    b.flow(lb, app1, "");
    b.flow(lb, app2, "");
    b.flow(app1, db, "");
    let e = b.flow(app2, db, "");
    b.flow(app1, erp, "API");
    let mut d = b.finish("technical");
    if let Some(e) = d.edge_mut(e) {
        e.start_arrow = ArrowKind::Arrow;
    }
    d.layout.algo = LayoutAlgo::Layered;
    d.layout.direction = Direction::LeftRight;
    d
}

fn logistics() -> Diagram {
    let mut b = B::new("", DiagramKind::Flowchart);
    b.d.name = b.s("Production & logistics", "Produzione e logistica").into();
    let steps = [
        (ShapeKind::Parallelogram, "Raw materials", "Materie prime", "package"),
        (ShapeKind::Rect, "Goods receipt & inspection", "Accettazione e controllo", "check"),
        (ShapeKind::Database, "Raw material stock", "Magazzino MP", "database"),
        (ShapeKind::Rect, "Machining", "Lavorazione", "gear"),
        (ShapeKind::Rect, "Assembly", "Assemblaggio", "wrench"),
        (ShapeKind::Diamond, "Final test OK?", "Collaudo OK?", "check"),
        (ShapeKind::Rect, "Packaging", "Imballaggio", "package"),
        (ShapeKind::Terminal, "Shipping", "Spedizione", "truck"),
    ];
    let mut ids = Vec::new();
    for (i, (shape, en, it, icon)) in steps.iter().enumerate() {
        let t = b.s(en, it).to_string();
        let id = b.block(*shape, &t, i as f32 * 10.0, 0.0, 170.0, if *shape == ShapeKind::Diamond { 90.0 } else { 62.0 });
        b.d.node_mut(id).unwrap().icon = Some(icon.to_string());
        ids.push(id);
    }
    for w in ids.windows(2) {
        b.flow(w[0], w[1], "");
    }
    let back = b.flow(ids[5], ids[4], b.s("no – rework", "no – rilavora"));
    let mut d = b.finish("industrial");
    d.layout.algo = LayoutAlgo::Layered;
    d.layout.direction = Direction::LeftRight;
    crate::layout::layered_layout(&mut d);
    if let Some(e) = d.edge_mut(back) {
        e.from_side = Side::Bottom;
        e.to_side = Side::Bottom;
    }
    d
}

fn raci() -> Diagram {
    let mut b = B::new("", DiagramKind::Block);
    b.d.name = b.s("Responsibility matrix (RACI)", "Matrice RACI").into();
    let roles = [b.s("Plant Manager", "Dir. Stabilimento"), b.s("Production", "Produzione"), b.s("Quality", "Qualità"), b.s("Maintenance", "Manutenzione")];
    let tasks = [
        b.s("Production plan", "Piano di produzione"),
        b.s("Line start-up", "Avvio linea"),
        b.s("Quality inspection", "Controllo qualità"),
        b.s("Preventive maintenance", "Manutenzione preventiva"),
    ];
    let values = [["A", "R", "C", "I"], ["I", "R", "C", "A"], ["I", "C", "R", "I"], ["A", "C", "I", "R"]];
    let (cw, ch, fw) = (130.0, 44.0, 200.0);
    let header = b.block(ShapeKind::Rect, b.s("Activity / Role", "Attività / Ruolo"), 0.0, 0.0, fw, ch);
    let _ = header;
    let roles: Vec<String> = roles.iter().map(|s| s.to_string()).collect();
    let tasks: Vec<String> = tasks.iter().map(|s| s.to_string()).collect();
    for (i, r) in roles.iter().enumerate() {
        b.block(ShapeKind::Rect, r, fw + i as f32 * cw, 0.0, cw, ch);
    }
    for (j, t) in tasks.iter().enumerate() {
        b.block(ShapeKind::Rect, t, 0.0, ch + j as f32 * ch, fw, ch);
        for i in 0..roles.len() {
            b.block(ShapeKind::Rect, values[j][i], fw + i as f32 * cw, ch + j as f32 * ch, cw, ch);
        }
    }
    let legend = b.block(
        ShapeKind::Note,
        b.s("R = Responsible  A = Accountable\nC = Consulted  I = Informed", "R = Esegue  A = Approva\nC = Consultato  I = Informato"),
        fw + roles.len() as f32 * cw + 40.0,
        0.0,
        210.0,
        80.0,
    );
    let mut d = b.finish("minimal");
    let palette = [("R", [46, 125, 50, 255]), ("A", [198, 40, 40, 255]), ("C", [245, 166, 35, 255]), ("I", [31, 94, 160, 255])];
    for n in d.nodes.iter_mut() {
        n.style.corner_radius = 0.0;
        n.style.shadow = false;
        if let Some((_, c)) = palette.iter().find(|(k, _)| n.text == *k) {
            n.style.fill = crate::util::lighter(*c, 0.75);
            n.style.text_color = *c;
            n.style.bold = true;
        } else if n.y < 1.0 || n.x < 1.0 {
            n.style.fill = [234, 239, 245, 255];
            n.style.bold = true;
        }
        if n.id == legend {
            n.style.fill = [255, 249, 219, 255];
            n.style.h_align = HAlign::Left;
            n.style.font_size = 11.0;
        }
    }
    d.layout.algo = LayoutAlgo::Grid;
    d
}

/// The project shown at first start: a corporate org chart plus a flowchart.
pub fn welcome_project() -> Project {
    let mut p = Project::default();
    p.meta.name = if crate::i18n::is_italian() { "Esempio".into() } else { "Sample".into() };
    p.meta.category = "Samples".into();
    let mut d1 = build("org_corporate");
    d1.id = 1;
    let mut d2 = build("flow_process");
    d2.id = 2;
    p.diagrams = vec![d1, d2];
    p
}
