HEX = 0XDEADBEEF
OCTAL = 0O777
BINARY = 0B1010
BIG = 1E10
SMALL = 1.5E-3
COMPLEX = 10J
MIXED = 0xAbCdEf
UNDERSCORE = 1_000_000

def arithmetic(a, b, c):
    x = a**2 + b**-1 - (c * (a + b)) / ((a - c) // 2) % 3
    y = -a ** b
    z = (-a) ** b
    w = not a or b and c
    v = (a if b else c) if a else (b or c)
    shifted = a << 2 | b >> 1 & c ^ ~a
    total = a + \
        b + \
        c
    return x, y, z, w, v, shifted, total

def long_expression(first_value, second_value, third_value, fourth_value):
    return first_value * second_value + third_value * fourth_value - first_value / second_value + third_value
