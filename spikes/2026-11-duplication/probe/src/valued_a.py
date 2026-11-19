def greet(user, visits):
    if visits > 3:
        return "Welcome back, " + user.name
    if user.name is None:
        return "Hello, stranger"
    return "Hello, " + user.name
