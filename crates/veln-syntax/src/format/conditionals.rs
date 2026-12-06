use super::source_layout::push_indent;
use crate::Expr;

pub(super) fn format_conditional_chain<'a>(
    branches: impl IntoIterator<Item = (&'a Expr, &'a Expr)>,
    fallback: Option<&Expr>,
    indent: usize,
    render_condition: &impl Fn(&Expr, usize) -> String,
    render_body: &impl Fn(&Expr, usize) -> String,
) -> String {
    let mut text = String::new();
    for (index, (condition, body)) in branches.into_iter().enumerate() {
        if index == 0 {
            text.push_str("if ");
        } else {
            push_indent(&mut text, indent);
            text.push_str("else if ");
        }
        text.push_str(&render_condition(condition, indent));
        text.push('\n');
        push_indent(&mut text, indent + 1);
        text.push_str(&render_body(body, indent + 1));
        text.push('\n');
    }
    if let Some(fallback) = fallback {
        push_indent(&mut text, indent);
        text.push_str("else\n");
        push_indent(&mut text, indent + 1);
        text.push_str(&render_body(fallback, indent + 1));
        text.push('\n');
    }
    push_indent(&mut text, indent);
    text.push_str("end");
    text
}
