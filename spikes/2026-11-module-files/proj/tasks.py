import json
import celery
from celery import shared_task


def t():
    json.dumps(1)
    celery.thing()
    return shared_task()
