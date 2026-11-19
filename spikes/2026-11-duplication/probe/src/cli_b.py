def add_arguments(parser):
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("path", nargs="?", type=str)
    group.add_argument("--from-file", dest="listing", metavar="FILE")
    parser.add_argument("--since", type=parse_date, default=None)
    parser.add_argument("--limit", type=int, default=100, choices=range(1, 1000))
    parser.set_defaults(handler=run_import, retries=3)
    return group
