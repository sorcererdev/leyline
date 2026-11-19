def merge_rows(left, right, key):
    merged = {}
    for row in left:
        merged[row[key]] = dict(row)
    for row in right:
        found = merged.get(row[key])
        if found is None:
            merged[row[key]] = dict(row)
        else:
            found.update(row)
    return [merged[k] for k in sorted(merged)]
