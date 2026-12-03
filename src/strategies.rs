//! Shared, shrinking inputs. References are generated from the declared IDs so
//! removing an edge or shrinking the node count always leaves valid grammar.
use crate::mermaid::NodeShape;
use crate::render::{Color, DiagramKind, RenderedBlock, SpanStyle, StyledLine, StyledSpan};
use proptest::prelude::*;
use std::fmt::Write as _;

pub(crate) fn model_config(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(cases),
        failure_persistence: Some(Box::new(
            proptest::test_runner::FileFailurePersistence::SourceParallel("proptest-regressions"),
        )),
        ..ProptestConfig::default()
    }
}

pub(crate) fn width() -> impl Strategy<Value = u16> {
    1u16..=300
}
pub(crate) fn unicode() -> impl Strategy<Value = String> {
    prop::collection::vec(any::<char>(), 0..100).prop_map(|v| v.into_iter().collect())
}
pub(crate) fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec!['a', 'Z', '0', ' ', 'é', '漢', '🦀', '\u{301}']),
        0..60,
    )
    .prop_map(|v| v.into_iter().collect())
}
pub(crate) fn styled_line() -> impl Strategy<Value = StyledLine> {
    (
        0usize..10,
        prop::collection::vec(
            (
                text(),
                any::<bool>(),
                any::<bool>(),
                any::<bool>(),
                any::<bool>(),
            ),
            0..6,
        ),
    )
        .prop_map(|(indent, spans)| {
            let mut result = vec![StyledSpan::plain(" ".repeat(indent))];
            result.extend(
                spans
                    .into_iter()
                    .map(|(text, bold, italic, dim, color)| StyledSpan {
                        text,
                        style: SpanStyle {
                            bold,
                            italic,
                            dim,
                            fg: color.then_some(Color::Cyan),
                        },
                    }),
            );
            StyledLine { spans: result }
        })
}
pub(crate) fn line_text(line: &StyledLine) -> String {
    line.spans.iter().map(|s| s.text.as_str()).collect()
}
pub(crate) fn significant(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}
pub(crate) fn styled_chars(line: &StyledLine) -> Vec<(char, SpanStyle)> {
    line.spans
        .iter()
        .flat_map(|s| s.text.chars().map(|c| (c, s.style.clone())))
        .collect()
}

/// Each fragment carries its visible payload independently of Markdown parsing.
/// Formatting delimiters, destination metadata and table separators are syntax.
/// Math delimiters remain visible as part of the raw-source fallback.
pub(crate) fn markdown() -> impl Strategy<Value = (String, String)> {
    prop::collection::vec((0u8..11, "[a-zA-Zé漢]{1,12}"), 1..12).prop_map(|parts| {
        let mut source = String::new();
        let mut expected = String::new();
        for (kind, word) in parts {
            let fragment = match kind {
                0 => format!("# {word}"),
                1 => format!("**{word}**"),
                2 => format!("- {word}"),
                3 => format!("```rust\n{word}\n```"),
                4 => format!("```mermaid\n{word}\n```"),
                5 => format!("| {word} |\n| --- |"),
                6 => format!("[{word}](https://example.test)"),
                7 => format!("![{word}](image.png)"),
                8 => format!("${word}$"),
                9 => format!("$$\n{word}\n$$"),
                _ => word.clone(),
            };
            source.push_str(&fragment);
            source.push_str("\n\n");
            match kind {
                8 => write!(expected, "${word}$").expect("writing to a String cannot fail"),
                9 => write!(expected, "$${word}$$").expect("writing to a String cannot fail"),
                _ => expected.push_str(&word),
            }
        }
        (source, expected)
    })
}

#[derive(Debug, Clone)]
pub(crate) struct GraphInput {
    pub(crate) direction: &'static str,
    pub(crate) labels: Vec<String>,
    pub(crate) edges: Vec<(usize, usize)>,
}
pub(crate) fn graph() -> impl Strategy<Value = GraphInput> {
    (
        prop::sample::select(vec!["TD", "BT", "LR", "RL"]),
        prop::collection::vec("[a-zé漢]{0,8}", 1..10),
    )
        .prop_flat_map(|(direction, labels)| {
            let n = labels.len();
            (
                Just(direction),
                Just(labels),
                prop::collection::vec((0..n, 0..n), 0..20),
            )
        })
        .prop_map(|(direction, labels, edges)| GraphInput {
            direction,
            labels,
            edges,
        })
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Topology {
    Dag,
    Cyclic,
}

impl GraphInput {
    pub(crate) fn flowchart(&self, topology: Topology) -> String {
        let dag = topology == Topology::Dag;
        let mut s = format!("graph {}\n", self.direction);
        for (i, label) in self.labels.iter().enumerate() {
            writeln!(s, "N{i}[node{i}X{label}]").expect("writing to a String cannot fail");
        }
        for (i, &(a, b)) in self.edges.iter().enumerate() {
            if dag && a == b {
                continue;
            }
            let (a, b) = if dag { (a.min(b), a.max(b)) } else { (a, b) };
            writeln!(s, "N{a} -->|edge{i}X| N{b}").expect("writing to a String cannot fail");
        }
        s
    }
    pub(crate) fn sequence(&self) -> String {
        let mut s = "sequenceDiagram\n".to_string();
        for (i, label) in self.labels.iter().enumerate() {
            writeln!(s, "participant N{i} as node{i}X{label}")
                .expect("writing to a String cannot fail");
        }
        for (i, (a, b)) in self.edges.iter().enumerate() {
            writeln!(s, "N{a}->>N{b}: edge{i}X").expect("writing to a String cannot fail");
        }
        s
    }
    pub(crate) fn er(&self) -> String {
        let mut s = format!("erDiagram\ndirection {}\n", self.direction);
        for (i, label) in self.labels.iter().enumerate() {
            write!(s, "N{i} {{\n string field{i} \"{label}\"\n}}\n")
                .expect("writing to a String cannot fail");
        }
        for (i, (a, b)) in self.edges.iter().enumerate() {
            writeln!(s, "N{a} ||--o{{ N{b} : edge{i}X").expect("writing to a String cannot fail");
        }
        s
    }
}

/// Separators between the words of a label. Quoted labels may also hold the
/// delimiters that would otherwise close the shape or the edge label.
const PLAIN_NODE_SEPARATORS: &[&str] = &[" ", "<br/>"];
const QUOTED_NODE_SEPARATORS: &[&str] = &[
    " ", "<br/>", "]", ")", "}", "|", "[", "(", "{", " --> ", " & ", "-",
];
const PLAIN_EDGE_SEPARATORS: &[&str] = &[" "];
const QUOTED_EDGE_SEPARATORS: &[&str] = &[" ", "|", "]", "(", " --> ", "&"];

/// A label as written in the source, and the text the parser must produce.
#[derive(Debug, Clone)]
struct Label {
    source: String,
    expected: String,
}

fn label_text(separators: &'static [&'static str]) -> impl Strategy<Value = String> {
    (
        prop::collection::vec("[a-zé漢]{1,6}", 1..4),
        prop::collection::vec(prop::sample::select(separators), 3),
    )
        .prop_map(|(words, separators)| {
            let mut text = words[0].clone();
            for (word, separator) in words[1..].iter().zip(separators) {
                text.push_str(separator);
                text.push_str(word);
            }
            text
        })
}
fn plain_label(separators: &'static [&'static str]) -> impl Strategy<Value = Label> {
    label_text(separators).prop_map(|text| Label {
        expected: text.replace("<br/>", " / "),
        source: text,
    })
}
fn quoted_label(separators: &'static [&'static str]) -> impl Strategy<Value = Label> {
    label_text(separators).prop_map(|text| Label {
        source: format!("\"{text}\""),
        expected: text.replace("<br/>", " / "),
    })
}

#[derive(Debug, Clone)]
struct FlowNode {
    prefix: &'static str,
    /// Opening and closing brackets; `None` for a bare id.
    brackets: Option<(&'static str, &'static str, NodeShape)>,
    label: Label,
    /// Declared on its first edge rather than on a line of its own.
    inline: bool,
    styled: bool,
}

fn flow_node() -> impl Strategy<Value = FlowNode> {
    (
        prop::sample::select(vec!["N", "node_"]),
        prop::option::of(prop::sample::select(vec![
            ("[", "]", NodeShape::Rect),
            ("(", ")", NodeShape::Rounded),
            ("{", "}", NodeShape::Diamond),
            ("((", "))", NodeShape::Circle),
        ])),
        prop_oneof![
            plain_label(PLAIN_NODE_SEPARATORS),
            quoted_label(QUOTED_NODE_SEPARATORS),
        ],
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(prefix, brackets, label, inline, styled)| FlowNode {
            prefix,
            brackets,
            label,
            inline,
            styled,
        })
}

#[derive(Debug, Clone)]
struct FlowEdge {
    from: usize,
    to: usize,
    operator: &'static str,
    label: Option<Label>,
    styled: bool,
}

fn flow_edge(n: usize) -> impl Strategy<Value = FlowEdge> {
    (
        0..n,
        0..n,
        prop::sample::select(vec!["-->", "---", "-.->", "==>"]),
        prop::option::of(prop_oneof![
            plain_label(PLAIN_EDGE_SEPARATORS),
            quoted_label(QUOTED_EDGE_SEPARATORS),
        ]),
        any::<bool>(),
    )
        .prop_map(|(from, to, operator, label, styled)| FlowEdge {
            from,
            to,
            operator,
            label,
            styled,
        })
}

/// A flowchart using the grammar the parser supports (shapes, edge operators
/// and labels, quoted labels, `<br/>`, a subgraph, `style`, `classDef`,
/// `class` and `linkStyle`), with what it must parse to.
#[derive(Debug, Clone)]
pub(crate) struct FlowchartInput {
    pub(crate) source: String,
    /// `(id, label, shape)` in order of first appearance.
    pub(crate) nodes: Vec<(String, String, NodeShape)>,
    /// `(from, to, label)` in source order.
    pub(crate) edges: Vec<(String, String, Option<String>)>,
    /// Ids declared inside the subgraph, if there is one.
    pub(crate) subgraph: Option<Vec<String>>,
    pub(crate) styled_nodes: Vec<String>,
    pub(crate) styled_edges: Vec<usize>,
}

pub(crate) fn flowchart() -> impl Strategy<Value = FlowchartInput> {
    prop::collection::vec(flow_node(), 1..8)
        .prop_flat_map(|nodes| {
            let n = nodes.len();
            (
                prop::sample::select(vec!["graph", "flowchart"]),
                prop::sample::select(vec!["TD", "TB", "BT", "LR", "RL"]),
                Just(nodes),
                prop::collection::vec(flow_edge(n), 0..12),
                prop::option::of((0..n, 1..=n)),
            )
        })
        .prop_map(|(keyword, direction, nodes, edges, subgraph)| {
            let mut writer = FlowWriter::new(keyword, direction, nodes);
            let members = subgraph.map(|(start, len)| start..(start + len).min(writer.nodes.len()));
            writer.declarations(members.as_ref());
            writer.edges(&edges);
            writer.styles(&edges);
            writer.finish(&edges, members)
        })
}

/// Writes a generated flowchart, recording the order in which nodes appear.
struct FlowWriter {
    source: String,
    nodes: Vec<FlowNode>,
    order: Vec<usize>,
}

impl FlowWriter {
    fn new(keyword: &str, direction: &str, nodes: Vec<FlowNode>) -> Self {
        Self {
            source: format!("{keyword} {direction}\n%% generated\n"),
            nodes,
            order: Vec::new(),
        }
    }
    fn id(&self, i: usize) -> String {
        format!("{}{i}", self.nodes[i].prefix)
    }
    /// The node as written where it is declared: `N0["label"]`, or the bare id.
    fn declaration(&self, i: usize) -> String {
        match &self.nodes[i].brackets {
            Some((open, close, _)) => {
                format!("{}{open}{}{close}", self.id(i), self.nodes[i].label.source)
            }
            None => self.id(i),
        }
    }
    fn expected_label(&self, i: usize) -> String {
        match self.nodes[i].brackets {
            Some(_) => self.nodes[i].label.expected.clone(),
            None => self.id(i),
        }
    }
    fn declare_line(&mut self, i: usize) {
        let declaration = self.declaration(i);
        writeln!(self.source, "    {declaration}").expect("writing to a String cannot fail");
        self.order.push(i);
    }
    /// A node on an edge: its declaration the first time, then its id.
    fn reference(&mut self, i: usize) -> String {
        if self.order.contains(&i) {
            self.id(i)
        } else {
            self.order.push(i);
            self.declaration(i)
        }
    }
    /// Own-line declarations, the subgraph members among them. Membership
    /// comes from where a node is declared, so members are never inline.
    fn declarations(&mut self, members: Option<&std::ops::Range<usize>>) {
        for i in 0..self.nodes.len() {
            let member = members.is_some_and(|m| m.contains(&i));
            if members.is_some_and(|m| m.start == i) {
                self.source.push_str("    subgraph SG[\"group\"]\n");
            }
            if member || !self.nodes[i].inline {
                self.declare_line(i);
            }
            if members.is_some_and(|m| m.end == i + 1) {
                self.source.push_str("    end\n");
            }
        }
    }
    /// One line per chain: consecutive edges sharing an endpoint continue it.
    fn edges(&mut self, edges: &[FlowEdge]) {
        let mut previous_to = None;
        for edge in edges {
            if previous_to != Some(edge.from) {
                if previous_to.is_some() {
                    self.source.push('\n');
                }
                let term = self.reference(edge.from);
                write!(self.source, "    {term}").expect("writing to a String cannot fail");
            }
            let label = edge
                .label
                .as_ref()
                .map_or(String::new(), |l| format!("|{}|", l.source));
            let term = self.reference(edge.to);
            write!(self.source, " {}{label} {term}", edge.operator)
                .expect("writing to a String cannot fail");
            previous_to = Some(edge.to);
        }
        if previous_to.is_some() {
            self.source.push('\n');
        }
        for i in 0..self.nodes.len() {
            if !self.order.contains(&i) {
                self.declare_line(i);
            }
        }
    }
    fn styled_nodes(&self) -> Vec<String> {
        self.order
            .iter()
            .filter(|&&i| self.nodes[i].styled)
            .map(|&i| self.id(i))
            .collect()
    }
    /// Styled nodes alternate between `class` and `style`.
    fn styles(&mut self, edges: &[FlowEdge]) {
        let styled = self.styled_nodes();
        let (by_class, by_style): (Vec<_>, Vec<_>) =
            styled.iter().enumerate().partition(|(i, _)| i % 2 == 0);
        if !by_class.is_empty() {
            let ids: Vec<&str> = by_class.iter().map(|(_, id)| id.as_str()).collect();
            writeln!(self.source, "    classDef hot fill:#f96,stroke:#333")
                .expect("writing to a String cannot fail");
            writeln!(self.source, "    class {} hot", ids.join(","))
                .expect("writing to a String cannot fail");
        }
        for (_, id) in by_style {
            writeln!(self.source, "    style {id} fill:#9f6,color:#000")
                .expect("writing to a String cannot fail");
        }
        for (index, edge) in edges.iter().enumerate() {
            if edge.styled {
                writeln!(
                    self.source,
                    "    linkStyle {index} stroke:#f00,stroke-width:2px"
                )
                .expect("writing to a String cannot fail");
            }
        }
    }
    fn finish(self, edges: &[FlowEdge], members: Option<std::ops::Range<usize>>) -> FlowchartInput {
        let shape = |i: usize| {
            self.nodes[i]
                .brackets
                .as_ref()
                .map_or(NodeShape::Rect, |(_, _, shape)| shape.clone())
        };
        FlowchartInput {
            nodes: self
                .order
                .iter()
                .map(|&i| (self.id(i), self.expected_label(i), shape(i)))
                .collect(),
            edges: edges
                .iter()
                .map(|e| {
                    let label = e.label.as_ref().map(|l| l.expected.clone());
                    (self.id(e.from), self.id(e.to), label)
                })
                .collect(),
            subgraph: members.map(|m| m.map(|i| self.id(i)).collect()),
            styled_nodes: self.styled_nodes(),
            styled_edges: edges
                .iter()
                .enumerate()
                .filter(|(_, e)| e.styled)
                .map(|(i, _)| i)
                .collect(),
            source: self.source,
        }
    }
}

/// The formula every generated math block draws.
pub(crate) const MATH_TEX: &str = r"\frac{a}{b}";

pub(crate) fn rendered_blocks() -> impl Strategy<Value = Vec<RenderedBlock>> {
    prop::collection::vec(
        prop_oneof![
            prop::collection::vec(styled_line(), 0..5).prop_map(RenderedBlock::Lines),
            (
                prop::collection::vec(styled_line(), 0..8),
                0usize..20,
                0usize..20
            )
                .prop_map(|(lines, node_count, edge_count)| RenderedBlock::Diagram {
                    lines,
                    node_count,
                    edge_count,
                    kind: DiagramKind::Flowchart,
                    image: None,
                }),
            text().prop_map(|alt| RenderedBlock::Image {
                alt,
                url: "test.png".into()
            }),
            prop::collection::vec(styled_line(), 0..5).prop_map(|lines| RenderedBlock::Math {
                lines,
                image: std::sync::Arc::new(crate::math::MathImage::new(
                    MATH_TEX,
                    crate::theme::Theme::default_theme()
                )),
            }),
        ],
        0..10,
    )
}

#[derive(Debug, Clone)]
pub(crate) enum PagerOp {
    Key(u8),
    Search(String),
    Resize(u16, u16),
    Reload(Vec<RenderedBlock>),
    ReloadDiagram(GraphInput),
    ToggleTwice,
    ImageToggleTwice,
}
pub(crate) fn pager_ops() -> impl Strategy<Value = Vec<PagerOp>> {
    prop::collection::vec(
        prop_oneof![
            8 => (0u8..13).prop_map(PagerOp::Key),
            2 => prop::sample::select(vec!["a", "漢", "node", "", "missing", "IMAGE"]).prop_map(|s| PagerOp::Search(s.into())),
            2 => (width(),0u16..50).prop_map(|(w,h)| PagerOp::Resize(w,h)),
            1 => rendered_blocks().prop_map(PagerOp::Reload),
        1 => graph().prop_map(PagerOp::ReloadDiagram),
            1 => Just(PagerOp::ToggleTwice),
            1 => Just(PagerOp::ImageToggleTwice),
        ],
        0..60,
    )
}
