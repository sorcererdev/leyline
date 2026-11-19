def greet(user, visits):
    if visits > 10:
        return "Good to see you again, " + user.name
    if user.name is None:
        return "Hi there"
    return "Hi, " + user.name
