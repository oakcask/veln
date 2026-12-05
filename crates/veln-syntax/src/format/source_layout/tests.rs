use super::*;

#[test]
fn end_leading_comments_use_exclusive_lower_and_inclusive_upper_bounds() {
    let comments = LineComments::default();
    for line in [2, 4, 6, 8] {
        comments
            .before
            .borrow_mut()
            .insert(line, vec![format!("# owner {line}")]);
    }
    let mut out = String::new();
    comments.emit_before_first_after(2, 6, &mut out, 1);
    assert_eq!(out, "\t# owner 4\n");
    assert!(comments.before.borrow().contains_key(&2));
    assert!(comments.before.borrow().contains_key(&6));
    assert!(comments.before.borrow().contains_key(&8));

    // Consume only the next owner, including an owner exactly on the upper bound.
    comments.emit_before_first_after(2, 6, &mut out, 1);
    assert_eq!(out, "\t# owner 4\n\t# owner 6\n");
    comments.emit_before_first_after(2, 6, &mut out, 1);
    assert_eq!(out, "\t# owner 4\n\t# owner 6\n");
    assert!(comments.before.borrow().contains_key(&8));
}

#[test]
fn empty_or_reversed_end_comment_ranges_do_not_consume_owners() {
    let comments = LineComments::default();
    for line in [0, 1, usize::MAX] {
        comments
            .before
            .borrow_mut()
            .insert(line, vec![format!("# owner {line}")]);
    }
    let mut out = String::new();
    for (after, through) in [(0, 0), (1, 0), (usize::MAX, 0), (usize::MAX, usize::MAX)] {
        comments.emit_before_first_after(after, through, &mut out, 0);
    }
    assert!(out.is_empty());
    assert_eq!(comments.before.borrow().len(), 3);

    comments.emit_before_first_after(usize::MAX - 1, usize::MAX, &mut out, 0);
    assert_eq!(out, format!("# owner {}\n", usize::MAX));
    assert_eq!(comments.before.borrow().len(), 2);
}
