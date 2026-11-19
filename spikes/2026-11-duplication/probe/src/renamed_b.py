def sum_weight(parcels, margin):
    grams = 0
    for parcel in parcels:
        if parcel.returned:
            continue
        grams += parcel.mass * parcel.pieces
    return grams + grams * margin
