REGISTRY = {}

def register(name):
    def decorate(function):
        REGISTRY[name] = function
        return function
    return decorate

@register('a-rather-long-registration-name-that-will-not-fit-on-one-short-line')
def long_lines(first_parameter, second_parameter, third_parameter, fourth_parameter):
    if first_parameter is not None and second_parameter is not None and third_parameter not in fourth_parameter:
        return first_parameter
    value = first_parameter['some_key']['another_key'][second_parameter, third_parameter][fourth_parameter,]
    message = 'first part of the message ' + str(first_parameter) + ' second part of the message ' + str(second_parameter)
    callback = lambda item, index = 0, *rest, **options: (item, index, rest, options, first_parameter, second_parameter)
    del first_parameter[second_parameter], second_parameter[third_parameter], third_parameter[fourth_parameter]
    assert isinstance(first_parameter, dict), f'expected a dict but got {type(first_parameter).__name__!r} instead'
    return some_long_function_name_for_returning(value, message, callback) if second_parameter else None

def single_long_value(argument):
    return argument.attribute_one.attribute_two.attribute_three.attribute_four.attribute_five_long

def single_long_tuple(argument):
    return (argument.attribute_one.attribute_two.attribute_three.attribute_four.attribute_five_long,)

def nested_call(alpha, beta):
    return outer(inner_one(alpha, [1, 2, 3], {'k': beta}), inner_two(beta, (alpha, beta), {**alpha, 'z': 1}), inner_three())

def compare_chain(a, b, c, d, e):
    return a_long_name_one < b_long_name_two <= c_long_name_three == d_long_name_four != e_long_name_five

def subscripts(table):
    return table[very_long_index_name_one, very_long_index_name_two, very_long_index_name_three]

def comprehension_wrap(rows):
    return {row.identifier: [cell.value for cell in row.cells if cell.value is not None] for row in rows if row.visible}
