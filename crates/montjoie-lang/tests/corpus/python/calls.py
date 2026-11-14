import logging

logger = logging.getLogger(__name__)

def configure(application, settings, database_url, cache_backend, timeout_seconds = 30, retries = 3):
    application.configure(database=database_url, cache=cache_backend, timeout=timeout_seconds, retries=retries)
    result = application.services.registry.lookup('primary').connect(settings.host, settings.port).wait(timeout_seconds)
    logger.info('configured %s with %s and %s', application.name, database_url, cache_backend,)
    return result

def short(a,b,):
    return min(a,b,)

def wrapped(first_argument, second_argument):
    return some_function_with_a_long_name(first_argument, second_argument) + another_function_name(second_argument)

def builder():
    return (Query().select('id', 'name', 'email').where(active=True).order_by('-created').limit(100))

def kwargs_only(*, alpha, beta = None, **extra):
    return dict(alpha = alpha, beta = beta, **extra)

def positional(a, b, /, c, *args, d, **kwargs):
    return (a, b, c, args, d, kwargs)

def star_call(items, mapping):
    return combine(*items, **mapping)
