def add_arguments(parser):
    parser.add_argument("--dry-run", action="store_true", help="change nothing")
    parser.add_argument("--verbose", action="store_true", help="say more")
    parser.add_argument("--force", action="store_true", help="skip the check")
    parser.add_argument("--quiet", action="store_true", help="say nothing")
    return parser
