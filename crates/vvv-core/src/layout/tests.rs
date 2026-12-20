// SPDX-FileCopyrightText: 2026 Paul Bunch
// SPDX-License-Identifier: Apache-2.0

//! Layout tree unit tests: placement, removal collapse, moves, ratios,
//! geometry and snapshot restoration.

use super::*;
use crate::state::SplitSide;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn id(raw: u32) -> Result<ViewId, Box<dyn std::error::Error>> {
    ViewId::new(raw).ok_or_else(|| "invalid view id".into())
}

fn branch(raw: u32) -> Result<BranchId, Box<dyn std::error::Error>> {
    BranchId::new(raw).ok_or_else(|| "invalid branch id".into())
}

fn three_view_tree(
    one: ViewId,
    two: ViewId,
    three: ViewId,
) -> Result<LayoutTree, Box<dyn std::error::Error>> {
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(two), SplitSide::Bottom)?;
    Ok(tree)
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> LayoutRect {
    LayoutRect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn place_new_builds_root_and_splits_the_anchor_cell() -> TestResult {
    let mut tree = LayoutTree::new();
    let one = id(1)?;
    let two = id(2)?;
    let three = id(3)?;
    tree.place_new(one, None, SplitSide::Right)?;
    assert_eq!(tree.leaves(), [one]);
    assert_eq!(tree.ratio_for_view(one), None);

    tree.place_new(two, Some(one), SplitSide::Right)?;
    assert_eq!(tree.leaves(), [one, two]);
    assert_eq!(tree.ratio_for_view(one), Some(0.5));
    assert_eq!(tree.ratio_for_view(two), Some(0.5));

    tree.place_new(three, Some(one), SplitSide::Left)?;
    assert_eq!(tree.leaves(), [three, one, two]);
    assert_eq!(tree.ratio_for_view(three), Some(0.5));
    assert_eq!(tree.ratio_for_view(one), Some(0.5));
    Ok(())
}

#[test]
fn nested_two_by_two_geometry_has_single_separators() -> TestResult {
    let (one, two, three, four) = (id(1)?, id(2)?, id(3)?, id(4)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(one), SplitSide::Bottom)?;
    tree.place_new(four, Some(two), SplitSide::Bottom)?;
    assert_eq!(tree.leaves(), [one, three, two, four]);

    let area = rect(0.0, 0.0, 201.0, 101.0);
    let leaves = tree.leaf_rects(area, VIEW_SEPARATOR_CSS);
    assert_eq!(leaves.len(), 4);
    assert_eq!(
        leaves[0],
        LayoutLeaf {
            view: one,
            rect: rect(0.0, 0.0, 100.0, 50.0)
        }
    );
    assert_eq!(
        leaves[1],
        LayoutLeaf {
            view: three,
            rect: rect(0.0, 51.0, 100.0, 50.0)
        }
    );
    assert_eq!(
        leaves[2],
        LayoutLeaf {
            view: two,
            rect: rect(101.0, 0.0, 100.0, 50.0)
        }
    );
    assert_eq!(
        leaves[3],
        LayoutLeaf {
            view: four,
            rect: rect(101.0, 51.0, 100.0, 50.0)
        }
    );

    let separators = tree.separators(area, VIEW_SEPARATOR_CSS);
    assert_eq!(separators.len(), 3, "one separator per split node");
    assert_eq!(separators[0].orientation, Orientation::Horizontal);
    assert_eq!(separators[0].rect, rect(100.0, 0.0, 1.0, 101.0));
    assert_eq!(separators[0].first_view, three);
    assert_eq!(separators[0].second_view, two);
    assert_eq!(separators[1].rect, rect(0.0, 50.0, 100.0, 1.0));
    assert_eq!(separators[2].rect, rect(101.0, 50.0, 100.0, 1.0));
    Ok(())
}

#[test]
fn remove_collapses_parent_and_move_reorders_leaves() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(two), SplitSide::Right)?;
    assert_eq!(tree.leaves(), [one, two, three]);

    tree.move_to_index(three, 0)
        .map_err(|e| format!("move_to_index: {e}"))?;
    assert_eq!(tree.leaves(), [three, one, two]);
    tree.move_relative(two, three, SplitSide::Bottom)
        .map_err(|e| format!("move_relative: {e}"))?;
    assert_eq!(tree.leaves(), [three, two, one]);

    tree.remove(two).map_err(|e| format!("remove two: {e}"))?;
    assert_eq!(tree.leaves(), [three, one]);
    tree.remove(three)
        .map_err(|e| format!("remove three: {e}"))?;
    assert_eq!(tree.leaves(), [one]);
    assert_eq!(tree.ratio_for_view(one), None);
    assert!(matches!(tree.remove(two), Err(LayoutError::UnknownView(_))));
    tree.remove(one).map_err(|e| format!("remove one: {e}"))?;
    assert!(tree.is_empty());
    Ok(())
}

#[test]
fn ratio_edits_target_the_parent_split() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(two), SplitSide::Bottom)?;
    // root H(1, V(2, 3))
    assert_eq!(tree.ratio_for_view(one), Some(0.5));
    assert_eq!(tree.ratio_for_view(two), Some(0.5));
    assert_eq!(tree.ratio_for_view(three), Some(0.5));

    tree.set_ratio_for_view(two, 0.3)?;
    assert_eq!(tree.ratio_for_view(two), Some(0.3));
    assert_eq!(tree.ratio_for_view(three), Some(0.7));
    assert!((tree.ratio_for_view(one).unwrap_or_default() - 0.5).abs() < 1e-6);

    tree.set_separator_ratio(one, two, 0.25)?;
    assert_eq!(tree.ratio_for_view(one), Some(0.25));
    assert_eq!(tree.ratio_for_view(two), Some(0.3));

    assert!(matches!(
        tree.set_ratio_for_view(one, 0.0),
        Err(LayoutError::InvalidRatio)
    ));
    let mut single = LayoutTree::new();
    single.place_new(one, None, SplitSide::Right)?;
    assert!(matches!(
        single.set_ratio_for_view(one, 0.4),
        Err(LayoutError::NoParent(_))
    ));
    Ok(())
}

#[test]
fn nested_separator_ratio_uses_edge_leaves() -> TestResult {
    let (one, two, three, four) = (id(1)?, id(2)?, id(3)?, id(4)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(one), SplitSide::Bottom)?;
    tree.place_new(four, Some(two), SplitSide::Bottom)?;
    // root H(V(1, 3), V(2, 4))
    let separators = tree.separators(rect(0.0, 0.0, 201.0, 101.0), 1.0);
    let root_separator = separators[0];
    assert_eq!(root_separator.first_view, three);
    assert_eq!(root_separator.second_view, two);
    tree.set_separator_ratio(three, two, 0.25)?;
    assert!((tree.ratio_for_view(one).unwrap_or_default() - 0.5).abs() < 1e-6);
    let leaves = tree.leaf_rects(rect(0.0, 0.0, 201.0, 101.0), 1.0);
    assert!((leaves[0].rect.width - 50.0).abs() < 0.01);
    assert!((leaves[1].rect.width - 50.0).abs() < 0.01);
    assert!((leaves[2].rect.width - 150.0).abs() < 0.01);
    assert!((leaves[3].rect.width - 150.0).abs() < 0.01);
    Ok(())
}

#[test]
fn minimum_view_sizes_clamp_ratios_and_separator_drags() -> TestResult {
    let (one, two) = (id(1)?, id(2)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;

    let wide = rect(0.0, 0.0, 500.0, 300.0);
    let available = wide.width - VIEW_SEPARATOR_CSS;
    let (lower, upper, orientation) = tree
        .view_ratio_bounds(one, wide, VIEW_SEPARATOR_CSS)
        .ok_or("horizontal bounds")?;
    assert_eq!(orientation, Orientation::Horizontal);
    assert!((lower - MIN_VIEW_WIDTH_CSS / available).abs() < 1e-6);
    assert!((upper - (1.0 - MIN_VIEW_WIDTH_CSS / available)).abs() < 1e-6);
    let (clamped, orientation) = tree
        .clamp_view_ratio(one, 0.01, wide, VIEW_SEPARATOR_CSS)
        .ok_or("horizontal clamp")?;
    assert_eq!(orientation, Orientation::Horizontal);
    assert!(clamped >= lower && clamped <= upper);
    let mut clamped_tree = tree.clone();
    clamped_tree.set_ratio_for_view(one, clamped)?;
    let leaves = clamped_tree.leaf_rects(wide, VIEW_SEPARATOR_CSS);
    assert!((leaves[0].rect.width - MIN_VIEW_WIDTH_CSS).abs() < 0.5);
    assert!(leaves[1].rect.width >= MIN_VIEW_WIDTH_CSS);

    let tall = rect(0.0, 0.0, 300.0, 200.0);
    let mut vertical = LayoutTree::new();
    vertical.place_new(one, None, SplitSide::Bottom)?;
    vertical.place_new(two, Some(one), SplitSide::Bottom)?;
    let vertical_available = tall.height - VIEW_SEPARATOR_CSS;
    let (lower, _, orientation) = vertical
        .view_ratio_bounds(one, tall, VIEW_SEPARATOR_CSS)
        .ok_or("vertical bounds")?;
    assert_eq!(orientation, Orientation::Vertical);
    assert!((lower - MIN_VIEW_HEIGHT_CSS / vertical_available).abs() < 1e-6);
    let (clamped, _) = vertical
        .clamp_view_ratio(one, 0.01, tall, VIEW_SEPARATOR_CSS)
        .ok_or("vertical clamp")?;
    assert!(clamped >= lower);
    let mut vertical_clamped = vertical.clone();
    vertical_clamped.set_ratio_for_view(one, clamped)?;
    let leaves = vertical_clamped.leaf_rects(tall, VIEW_SEPARATOR_CSS);
    assert!((leaves[0].rect.height - MIN_VIEW_HEIGHT_CSS).abs() < 0.5);

    let drag_low = tree
        .separator_ratio_at(one, two, wide, -100.0, VIEW_SEPARATOR_CSS)
        .ok_or("low drag")?;
    assert!((drag_low - MIN_VIEW_WIDTH_CSS / available).abs() < 1e-6);
    let drag_high = tree
        .separator_ratio_at(one, two, wide, 1000.0, VIEW_SEPARATOR_CSS)
        .ok_or("high drag")?;
    assert!((drag_high - (1.0 - MIN_VIEW_WIDTH_CSS / available)).abs() < 1e-6);
    let drag_mid = tree
        .separator_ratio_at(one, two, wide, 250.0, VIEW_SEPARATOR_CSS)
        .ok_or("mid drag")?;
    assert!((drag_mid - 250.0 / available).abs() < 1e-6);

    let too_small = rect(0.0, 0.0, 150.0, 300.0);
    assert!(
        tree.clamp_view_ratio(one, 0.4, too_small, VIEW_SEPARATOR_CSS)
            .is_none()
    );
    assert!(
        tree.separator_ratio_at(one, two, too_small, 100.9, VIEW_SEPARATOR_CSS)
            .is_none()
    );
    Ok(())
}

#[test]
fn minimum_width_accounts_for_nested_subtrees() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(one), SplitSide::Left)?;
    assert_eq!(tree.leaves(), [three, one, two]);
    let area = rect(0.0, 0.0, 1000.0, 200.0);
    let drag = tree
        .separator_ratio_at(one, two, area, 0.0, VIEW_SEPARATOR_CSS)
        .ok_or("left drag")?;
    let available = area.width - VIEW_SEPARATOR_CSS;
    let min_first = 2.0 * MIN_VIEW_WIDTH_CSS + VIEW_SEPARATOR_CSS;
    assert!((drag - min_first / available).abs() < 1e-6);
    let mut clamped = tree.clone();
    clamped.set_separator_ratio(one, two, drag)?;
    let leaves = clamped.leaf_rects(area, VIEW_SEPARATOR_CSS);
    assert!(leaves[0].rect.width >= MIN_VIEW_WIDTH_CSS - 0.5);
    assert!(leaves[1].rect.width >= MIN_VIEW_WIDTH_CSS - 0.5);
    Ok(())
}

#[test]
fn linear_fallback_and_validation_are_deterministic() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let tree = LayoutTree::from_linear(&[one, two, three], Orientation::Horizontal);
    assert!(tree.is_valid());
    assert!(tree.matches_views(&[one, two, three]));
    assert_eq!(tree.leaves(), [one, two, three]);
    let leaves = tree.leaf_rects(rect(0.0, 0.0, 302.0, 100.0), 1.0);
    assert!((leaves[0].rect.width - 100.0).abs() < 0.5);
    assert!((leaves[1].rect.width - 100.0).abs() < 0.5);
    assert!((leaves[2].rect.width - 100.0).abs() < 0.5);
    let total: f32 = leaves.iter().map(|leaf| leaf.rect.width).sum();
    assert!((total - 300.0).abs() < 0.01);

    let b1 = branch(1)?;
    assert_eq!(tree.root_branch(), Some(b1));
    assert_eq!(tree.parent_branch(one), Some(b1));
    let b2 = branch(2)?;
    assert_eq!(tree.parent_branch(two), Some(b2));
    assert_eq!(tree.parent_branch(three), Some(b2));
    assert_eq!(tree.next_branch_id, 3);

    let duplicate = LayoutTree {
        root: Some(LayoutNode::Split {
            branch: b1,
            orientation: Orientation::Horizontal,
            ratio: 0.5,
            first: Box::new(LayoutNode::Leaf { view: one }),
            second: Box::new(LayoutNode::Leaf { view: one }),
        }),
        next_branch_id: 2,
    };
    assert!(!duplicate.is_valid());
    let bad_ratio = LayoutTree {
        root: Some(LayoutNode::Split {
            branch: b1,
            orientation: Orientation::Horizontal,
            ratio: 1.0,
            first: Box::new(LayoutNode::Leaf { view: one }),
            second: Box::new(LayoutNode::Leaf { view: two }),
        }),
        next_branch_id: 2,
    };
    assert!(!bad_ratio.is_valid());
    let zero_branch = LayoutTree {
        root: Some(LayoutNode::Split {
            branch: BranchId::default(),
            orientation: Orientation::Horizontal,
            ratio: 0.5,
            first: Box::new(LayoutNode::Leaf { view: one }),
            second: Box::new(LayoutNode::Leaf { view: two }),
        }),
        next_branch_id: 1,
    };
    assert!(!zero_branch.is_valid());
    let duplicate_branch = LayoutTree {
        root: Some(LayoutNode::Split {
            branch: b1,
            orientation: Orientation::Horizontal,
            ratio: 0.5,
            first: Box::new(LayoutNode::Split {
                branch: b1,
                orientation: Orientation::Horizontal,
                ratio: 0.5,
                first: Box::new(LayoutNode::Leaf { view: one }),
                second: Box::new(LayoutNode::Leaf { view: two }),
            }),
            second: Box::new(LayoutNode::Leaf { view: three }),
        }),
        next_branch_id: 2,
    };
    assert!(!duplicate_branch.is_valid());
    Ok(())
}

#[test]
fn branch_ids_are_monotonic_preserved_and_never_reused() -> TestResult {
    let (one, two, three, four, five) = (id(1)?, id(2)?, id(3)?, id(4)?, id(5)?);
    let (b1, b2, b3, b4) = (branch(1)?, branch(2)?, branch(3)?, branch(4)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    assert_eq!(tree.root_branch(), None);
    tree.place_new(two, Some(one), SplitSide::Right)?;
    assert_eq!(tree.root_branch(), Some(b1));
    assert_eq!(tree.parent_branch(one), Some(b1));
    assert_eq!(tree.parent_branch(two), Some(b1));

    tree.place_new(three, Some(one), SplitSide::Left)?;
    assert_eq!(tree.root_branch(), Some(b1), "root branch id preserved");
    assert_eq!(tree.parent_branch(three), Some(b2));
    assert_eq!(tree.parent_branch(one), Some(b2));
    assert_eq!(tree.parent_branch(two), Some(b1));
    assert_eq!(tree.leaves(), [three, one, two]);

    tree.remove(three)?;
    assert!(!tree.contains_branch(b2), "collapsed branch discarded");
    assert_eq!(tree.parent_branch(one), Some(b1));

    tree.place_new(four, Some(one), SplitSide::Bottom)?;
    assert_eq!(tree.parent_branch(four), Some(b3), "next split id used");
    assert!(!tree.contains_branch(b2), "collapsed id never reused");
    assert_eq!(tree.root_branch(), Some(b1));

    tree.remove(two)?;
    assert_eq!(tree.leaves(), [one, four]);
    assert_eq!(tree.root_branch(), Some(b3), "promoted branch becomes root");
    assert!(!tree.contains_branch(b1));

    tree.remove(four)?;
    assert_eq!(tree.leaves(), [one]);
    assert_eq!(tree.root_branch(), None);
    tree.place_new(five, Some(one), SplitSide::Right)?;
    assert_eq!(tree.root_branch(), Some(b4));
    Ok(())
}

#[test]
fn move_relative_to_branch_outside_view_preserves_branch_and_ratio() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let (b1, b2, b3) = (branch(1)?, branch(2)?, branch(3)?);
    let mut tree = three_view_tree(one, two, three)?;
    // root b1 H(one, b2 V(two, three))
    tree.set_ratio_for_view(two, 0.3)?;
    tree.move_relative_anchor(one, LayoutAnchor::Branch(b2), SplitSide::Right)?;
    assert_eq!(tree.leaves(), [two, three, one]);
    assert_eq!(tree.root_branch(), Some(b3));
    assert!(!tree.contains_branch(b1));
    assert!(tree.contains_branch(b2));
    assert_eq!(tree.parent_branch(two), Some(b2));
    assert_eq!(tree.parent_branch(three), Some(b2));
    assert_eq!(tree.parent_branch(one), Some(b3));
    assert_eq!(tree.ratio_for_view(two), Some(0.3));
    assert_eq!(tree.ratio_for_view(one), Some(0.5));
    Ok(())
}

#[test]
fn move_relative_to_parent_branch_wraps_surviving_sibling() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let (b1, b2, b3) = (branch(1)?, branch(2)?, branch(3)?);
    let mut tree = three_view_tree(one, two, three)?;
    tree.move_relative_anchor(two, LayoutAnchor::Branch(b2), SplitSide::Right)?;
    assert_eq!(tree.leaves(), [one, three, two]);
    assert_eq!(tree.root_branch(), Some(b1));
    assert!(!tree.contains_branch(b2));
    assert_eq!(tree.parent_branch(one), Some(b1));
    assert_eq!(tree.parent_branch(three), Some(b3));
    assert_eq!(tree.parent_branch(two), Some(b3));
    Ok(())
}

#[test]
fn move_relative_to_parent_branch_preserves_sibling_branch_node() -> TestResult {
    let (one, two, three, four) = (id(1)?, id(2)?, id(3)?, id(4)?);
    let (b1, b2, b3, b4) = (branch(1)?, branch(2)?, branch(3)?, branch(4)?);
    let mut tree = LayoutTree::new();
    tree.place_new(one, None, SplitSide::Right)?;
    tree.place_new(two, Some(one), SplitSide::Right)?;
    tree.place_new(three, Some(two), SplitSide::Right)?;
    tree.place_new(four, Some(three), SplitSide::Bottom)?;
    // root b1 H(one, b2 H(two, b3 V(three, four)))
    tree.move_relative_anchor(two, LayoutAnchor::Branch(b2), SplitSide::Left)?;
    assert_eq!(tree.leaves(), [one, two, three, four]);
    assert_eq!(tree.root_branch(), Some(b1));
    assert!(!tree.contains_branch(b2));
    assert!(tree.contains_branch(b3));
    assert_eq!(tree.parent_branch(two), Some(b4));
    assert_eq!(tree.parent_branch(three), Some(b3));
    assert_eq!(tree.parent_branch(four), Some(b3));
    Ok(())
}

#[test]
fn move_relative_to_ancestor_branch_preserves_target_branch() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let (b1, b2, b3) = (branch(1)?, branch(2)?, branch(3)?);
    let mut tree = three_view_tree(one, two, three)?;
    tree.set_ratio_for_view(one, 0.4)?;
    tree.move_relative_anchor(two, LayoutAnchor::Branch(b1), SplitSide::Left)?;
    assert_eq!(tree.leaves(), [two, one, three]);
    assert_eq!(tree.root_branch(), Some(b3));
    assert!(tree.contains_branch(b1));
    assert!(!tree.contains_branch(b2));
    assert_eq!(tree.parent_branch(two), Some(b3));
    assert_eq!(tree.parent_branch(one), Some(b1));
    assert_eq!(tree.parent_branch(three), Some(b1));
    assert_eq!(tree.ratio_for_view(one), Some(0.4));
    assert_eq!(tree.ratio_for_view(two), Some(0.5));
    Ok(())
}

#[test]
fn move_relative_to_root_places_nested_leaf_at_top_level() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let (b1, b2, b3) = (branch(1)?, branch(2)?, branch(3)?);
    let mut tree = three_view_tree(one, two, three)?;
    tree.move_relative_anchor(two, LayoutAnchor::Root, SplitSide::Left)?;
    assert_eq!(tree.leaves(), [two, one, three]);
    assert_eq!(tree.root_branch(), Some(b3));
    assert_eq!(tree.parent_branch(two), Some(b3));
    assert_eq!(tree.parent_branch(one), Some(b1));
    assert_eq!(tree.parent_branch(three), Some(b1));
    assert!(!tree.contains_branch(b2));

    let mut tree = three_view_tree(one, two, three)?;
    tree.move_relative_anchor(two, LayoutAnchor::Root, SplitSide::Right)?;
    assert_eq!(tree.leaves(), [one, three, two]);
    assert_eq!(tree.root_branch(), Some(b3));
    Ok(())
}

#[test]
fn branch_anchor_errors_are_atomic() -> TestResult {
    let (one, two, three, nine) = (id(1)?, id(2)?, id(3)?, id(9)?);
    let (b2, b99) = (branch(2)?, branch(99)?);
    let mut tree = three_view_tree(one, two, three)?;
    let snapshot = tree.clone();
    assert_eq!(
        tree.move_relative_anchor(one, LayoutAnchor::Branch(b99), SplitSide::Left),
        Err(LayoutError::UnknownBranch(b99))
    );
    assert_eq!(tree, snapshot);
    assert_eq!(
        tree.move_relative_anchor(one, LayoutAnchor::View(one), SplitSide::Left),
        Err(LayoutError::SameView)
    );
    assert_eq!(tree, snapshot);
    assert_eq!(
        tree.move_relative_anchor(nine, LayoutAnchor::Branch(b2), SplitSide::Left),
        Err(LayoutError::UnknownView(nine))
    );
    assert_eq!(tree, snapshot);

    let mut leaf = LayoutTree::new();
    leaf.place_new(one, None, SplitSide::Right)?;
    let leaf_snapshot = leaf.clone();
    assert_eq!(
        leaf.move_relative_anchor(one, LayoutAnchor::Root, SplitSide::Left),
        Err(LayoutError::NoRootBranch)
    );
    assert_eq!(leaf, leaf_snapshot);

    let mut empty = LayoutTree::new();
    assert_eq!(
        empty.move_relative_anchor(one, LayoutAnchor::Root, SplitSide::Left),
        Err(LayoutError::NoRootBranch)
    );
    assert!(empty.is_empty());
    Ok(())
}

#[test]
fn canonical_anchor_syntax_accepts_only_view_branch_and_root() -> TestResult {
    let one = id(1)?;
    let b12 = branch(12)?;
    assert_eq!(LayoutAnchor::parse("1"), Some(LayoutAnchor::View(one)));
    assert_eq!(LayoutAnchor::parse("b12"), Some(LayoutAnchor::Branch(b12)));
    assert_eq!(LayoutAnchor::parse("B12"), Some(LayoutAnchor::Branch(b12)));
    assert_eq!(LayoutAnchor::parse("root"), Some(LayoutAnchor::Root));
    assert_eq!(LayoutAnchor::parse("ROOT"), Some(LayoutAnchor::Root));
    assert_eq!(b12.to_string(), "12");
    for raw in [
        "b:1", "v:1", "view:1", "view1", "v1", "branch1", "branch:1", "r", "b0", "b", "0", "",
    ] {
        assert_eq!(LayoutAnchor::parse(raw), None, "accepted `{raw}`");
    }
    Ok(())
}

#[test]
fn branch_ids_round_trip_through_json_and_legacy_trees_normalize() -> TestResult {
    let (one, two, three) = (id(1)?, id(2)?, id(3)?);
    let tree = three_view_tree(one, two, three)?;
    let json = serde_json::to_string(&tree)?;
    assert!(json.contains("\"branch\":1"), "{json}");
    let decoded: LayoutTree = serde_json::from_str(&json)?;
    assert_eq!(decoded, tree);
    assert_eq!(decoded.root_branch(), Some(branch(1)?));
    assert_eq!(decoded.parent_branch(two), Some(branch(2)?));

    let mut legacy: LayoutTree = serde_json::from_str(
        r#"{
            "root": {
                "kind": "split",
                "orientation": "vertical",
                "ratio": 0.3,
                "first": {"kind": "leaf", "view": 1},
                "second": {
                    "kind": "split",
                    "orientation": "horizontal",
                    "ratio": 0.4,
                    "first": {"kind": "leaf", "view": 2},
                    "second": {"kind": "leaf", "view": 3}
                }
            }
        }"#,
    )?;
    assert_eq!(legacy.root_branch().map(BranchId::get), Some(0));
    legacy.normalize_branches();
    assert_eq!(legacy.root_branch(), Some(branch(1)?));
    assert_eq!(legacy.parent_branch(one), Some(branch(1)?));
    assert_eq!(legacy.parent_branch(two), Some(branch(2)?));
    assert_eq!(legacy.parent_branch(three), Some(branch(2)?));
    assert_eq!(legacy.ratio_for_view(one), Some(0.3));
    assert_eq!(legacy.ratio_for_view(two), Some(0.4));
    assert_eq!(legacy.next_branch_id, 3);
    assert!(legacy.is_valid());

    let mut duplicated: LayoutTree = serde_json::from_str(
        r#"{
            "root": {
                "kind": "split",
                "branch": 5,
                "orientation": "horizontal",
                "ratio": 0.5,
                "first": {"kind": "leaf", "view": 1},
                "second": {
                    "kind": "split",
                    "branch": 5,
                    "orientation": "horizontal",
                    "ratio": 0.5,
                    "first": {"kind": "leaf", "view": 2},
                    "second": {"kind": "leaf", "view": 3}
                }
            }
        }"#,
    )?;
    assert!(!duplicated.is_valid());
    duplicated.normalize_branches();
    assert_eq!(duplicated.root_branch(), Some(branch(1)?));
    assert_eq!(duplicated.parent_branch(two), Some(branch(2)?));
    assert_eq!(duplicated.next_branch_id, 3);

    let mut preserved: LayoutTree = serde_json::from_str(
        r#"{
            "root": {
                "kind": "split",
                "branch": 7,
                "orientation": "horizontal",
                "ratio": 0.5,
                "first": {"kind": "leaf", "view": 1},
                "second": {"kind": "leaf", "view": 2}
            }
        }"#,
    )?;
    preserved.normalize_branches();
    assert_eq!(preserved.root_branch(), Some(branch(7)?));
    assert_eq!(preserved.next_branch_id, 8);
    Ok(())
}
