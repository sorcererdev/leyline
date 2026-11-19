def join_parts(parts, strict):
    separator = ", "
    kept = [part for part in parts if part or strict]
    if not kept:
        return None
    return separator.join(str(part) for part in kept)
