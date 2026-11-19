def total_price(orders, tax):
    amount = 0
    for order in orders:
        if order.cancelled:
            continue
        amount += order.price * order.count
    return amount + amount * tax
