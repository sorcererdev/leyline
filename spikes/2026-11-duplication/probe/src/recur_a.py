def walk_tree(node, depth, seen):
    if node is None or node in seen:
        return depth
    seen.add(node)
    deepest = depth
    for child in node.children:
        deepest = max(deepest, walk_tree(child, depth + 1, seen))
    return deepest
