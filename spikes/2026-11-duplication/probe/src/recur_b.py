def visit_node(item, level, done):
    if item is None or item in done:
        return level
    done.add(item)
    lowest = level
    for part in item.parts:
        lowest = max(lowest, visit_node(part, level + 1, done))
    return lowest
