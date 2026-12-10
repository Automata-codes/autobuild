# Autobuild benchmark comparison

Original standardized-style tasks (SWE-bench/terminal-bench methodology:
isolated workspace → agent run → external checker). Frontier CLIs are
scored only where installs/accounts permit — see docs/OFFICIAL.md.

| Config | Pass | Mean s | Mean tools | Tool errors |
| --- | --- | --- | --- | --- |
| Autobuild full loop — suite v2 (4 tasks) | 4/4 (100%) | 9.5 | 7.8 | 0 |
| Autobuild full loop — full suite (9 tasks) | 9/9 (100%) | 7.4 | 6.1 | 0 |
| Ablation: max_turns=1, loop off — v2 (4) | 0/4 (0%) | 1.2 | 1.0 | 0 |
| Baseline: offline mock provider — v2 (4) | 0/4 (0%) | 0.0 | 0.0 | 0 |
| Baseline: offline mock provider — v1 subset (2) | 0/2 (0%) | 0.0 | 0.0 | 0 |

## Full suite detail (latest.json)

| Task | Result | Seconds | Tools | Errors |
| --- | --- | --- | --- | --- |
| add-slugify | PASS | 8.3 | 4 | 0 |
| csv-totals | PASS | 5.0 | 4 | 0 |
| duration-parser | PASS | 10.2 | 6 | 0 |
| fix-average | PASS | 5.2 | 4 | 0 |
| multifile-bugfix | PASS | 5.5 | 8 | 0 |
| project-scaffold | PASS | 4.2 | 7 | 0 |
| readme-from-code | PASS | 6.3 | 5 | 0 |
| rust-bugfix | PASS | 13.2 | 8 | 0 |
| terminal-fix-script | PASS | 8.7 | 9 | 0 |

## Official SWE-bench Lite subset (no-Docker protocol)

| Agent | Instance | Resolved | Agent s | Tools | Tokens | Cost $ | Patch B |
| --- | --- | --- | --- | --- | --- | --- | --- |
| autobuild | django__django-11797 | False | 175.5 | 19 | 89926 | 0.0 | 485 |
| autobuild | django__django-11815 | True | 133.8 | 22 | 148679 | 0.0 | 649 |
| autobuild | django__django-11848 | False | 121.9 | 17 | 69900 | 0.0 | 941 |
| autobuild t2 | django__django-11848 | False | 74.2 | 14 | 76443 | 0.0 | 615 |
| autobuild | django__django-11905 | False | 87.5 | 21 | 152183 | 0.0 | 786 |
| autobuild | django__django-11910 | False | 197.6 | 14 | 87762 | 0.0 | 0 |
| autobuild | django__django-11964 | True | 118.9 | 20 | 97646 | 0.0 | 1159 |
| autobuild | django__django-11999 | False | 50.5 | 15 | 91409 | 0.0 | 1190 |
| autobuild | django__django-12113 | False | 124.5 | 22 | 163945 | 0.0 | 633 |
| autobuild | django__django-12125 | False | 85.5 | 24 | 162286 | 0.0 | 2237 |
| autobuild | django__django-12184 | True | 69.9 | 16 | 101502 | 0.0 | 733 |
| autobuild | django__django-12284 | False | 78.8 | 19 | 108153 | 0.0 | 1977 |
| autobuild | django__django-12286 | True | 75.5 | 20 | 86273 | 0.0 | 967 |
| autobuild | django__django-12308 | False | 64.1 | 21 | 76284 | 0.0 | 609 |
| autobuild t2 | django__django-12308 | False | 96.7 | 21 | 80827 | 0.0 | 716 |
| autobuild t3 | django__django-12308 | False | 78.2 | 21 | 137021 | 0.0 | 609 |
| autobuild | django__django-12453 | True | 600.1 | 0 | 0 | 0 | 1187 |
| autobuild t2 | django__django-12453 | True | 59.0 | 24 | 154543 | 0.0 | 1187 |
| autobuild t3 | django__django-12453 | True | 62.5 | 24 | 155483 | 0.0 | 1147 |
| autobuild | django__django-12470 | False | 120.0 | 17 | 92438 | 0.0 | 832 |
| autobuild | django__django-12497 | True | 209.9 | 21 | 136640 | 0.0 | 1393 |
| autobuild | django__django-12589 | False | 44.2 | 20 | 177922 | 0.0 | 0 |
| autobuild | django__django-12700 | True | 55.4 | 13 | 89109 | 0.0 | 687 |
| autobuild t2 | django__django-12700 | False | 63.3 | 13 | 84481 | 0.0 | 592 |
| autobuild t3 | django__django-12700 | True | 111.4 | 21 | 139644 | 0.0 | 1177 |
| autobuild | django__django-12708 | True | 47.9 | 21 | 170564 | 0.0 | 786 |
| autobuild t2 | django__django-12708 | False | 62.4 | 20 | 87598 | 0.0 | 0 |
| autobuild t3 | django__django-12708 | False | 42.7 | 21 | 179959 | 0.0 | 0 |
| autobuild | django__django-12747 | True | 85.1 | 22 | 140028 | 0.0 | 1571 |
| autobuild | django__django-12856 | False | 72.0 | 22 | 128284 | 0.0 | 987 |
| autobuild t2 | django__django-12856 | False | 101.5 | 21 | 88528 | 0.0 | 358 |
| autobuild t3 | django__django-12856 | True | 84.8 | 23 | 130052 | 0.0 | 1724 |
| autobuild | django__django-12908 | True | 59.1 | 20 | 121638 | 0.0 | 514 |
| autobuild t2 | django__django-12908 | True | 39.1 | 16 | 108677 | 0.0 | 514 |
| autobuild t3 | django__django-12908 | True | 44.1 | 19 | 117001 | 0.0 | 514 |
| autobuild | django__django-12915 | False | 78.9 | 24 | 135408 | 0.0 | 995 |
| autobuild | django__django-12983 | True | 46.1 | 16 | 105206 | 0.0 | 528 |
| autobuild t2 | django__django-12983 | True | 23.3 | 8 | 50131 | 0.0 | 509 |
| autobuild t3 | django__django-12983 | True | 600.1 | 0 | 0 | 0 | 995 |
| autobuild | django__django-13028 | False | 96.0 | 20 | 103248 | 0.0 | 644 |
| autobuild | django__django-13033 | False | 75.9 | 15 | 113335 | 0.0 | 891 |
| autobuild | django__django-13158 | True | 140.4 | 23 | 105310 | 0.0 | 2711 |
| autobuild | django__django-13220 | False | 133.5 | 17 | 60117 | 0.0 | 1090 |
| autobuild | django__django-13230 | True | 58.2 | 23 | 181551 | 0.0 | 595 |
| autobuild | django__django-13265 | False | 90.3 | 19 | 97091 | 0.0 | 0 |
| autobuild | django__django-13315 | False | 52.9 | 22 | 154963 | 0.0 | 674 |
| autobuild | django__django-13401 | False | 85.7 | 19 | 75324 | 0.0 | 1671 |
| autobuild | django__django-13447 | False | 61.9 | 20 | 97668 | 0.0 | 509 |
| autobuild | django__django-13448 | False | 147.9 | 18 | 83901 | 0.0 | 0 |
| autobuild t2 | django__django-13448 | False | 165.6 | 20 | 107845 | 0.0 | 412 |
| autobuild t3 | django__django-13448 | False | 233.1 | 16 | 103090 | 0.0 | 0 |
| autobuild | django__django-13551 | False | 69.4 | 23 | 124420 | 0.0 | 1682 |
| autobuild | django__django-13590 | True | 26.3 | 7 | 35408 | 0.0 | 970 |
| autobuild | django__django-13658 | True | 99.5 | 21 | 152579 | 0.0 | 896 |
| autobuild t2 | django__django-13658 | True | 22.9 | 10 | 69352 | 0.0 | 896 |
| autobuild t3 | django__django-13658 | True | 43.4 | 22 | 141786 | 0.0 | 896 |
| autobuild | django__django-13660 | False | 36.4 | 11 | 46245 | 0.0 | 917 |
| autobuild | django__django-13710 | False | 88.2 | 20 | 134759 | 0.0 | 581 |
| autobuild | django__django-13757 | False | 130.7 | 17 | 69424 | 0.0 | 0 |
| autobuild t2 | django__django-13757 | False | 100.7 | 19 | 97890 | 0.0 | 497 |
| autobuild t3 | django__django-13757 | False | 54.2 | 14 | 62266 | 0.0 | 503 |
| autobuild | django__django-13768 | False | 68.4 | 19 | 94299 | 0.0 | 1065 |
| autobuild t2 | django__django-13768 | True | 45.2 | 21 | 122399 | 0.0 | 2946 |
| autobuild t3 | django__django-13768 | True | 62.1 | 16 | 93726 | 0.0 | 1043 |
| autobuild | django__django-13925 | True | 61.9 | 23 | 127581 | 0.0 | 537 |
| autobuild t2 | django__django-13925 | False | 89.8 | 21 | 128500 | 0.0 | 1819 |
| autobuild t3 | django__django-13925 | False | 77.0 | 21 | 135797 | 0.0 | 0 |
| autobuild | django__django-13933 | True | 75.4 | 21 | 172562 | 0.0 | 1212 |
| autobuild | django__django-13964 | False | 63.2 | 22 | 111319 | 0.0 | 728 |
| autobuild | django__django-14016 | False | 100.3 | 18 | 84782 | 0.0 | 440 |
| autobuild | django__django-14017 | False | 126.2 | 19 | 85727 | 0.0 | 645 |
| autobuild t2 | django__django-14017 | True | 64.8 | 22 | 111913 | 0.0 | 1050 |
| autobuild t3 | django__django-14017 | False | 88.2 | 10 | 39736 | 0.0 | 0 |
| autobuild | django__django-14155 | False | 99.7 | 22 | 102186 | 0.0 | 1114 |
| autobuild | django__django-14238 | False | 60.9 | 20 | 121998 | 0.0 | 651 |
| autobuild | django__django-14382 | False | 46.3 | 14 | 88879 | 0.0 | 751 |
| autobuild | django__django-14411 | False | 66.1 | 23 | 123150 | 0.0 | 518 |
| autobuild | django__django-14534 | False | 50.2 | 21 | 164992 | 0.0 | 420 |
| autobuild | django__django-14580 | True | 57.7 | 18 | 133323 | 0.0 | 599 |
| autobuild t2 | django__django-14580 | True | 42.2 | 21 | 147978 | 0.0 | 599 |
| autobuild | django__django-14608 | False | 56.5 | 25 | 158019 | 0.0 | 893 |
| autobuild | django__django-14667 | False | 139.7 | 19 | 86700 | 0.0 | 0 |
| autobuild | django__django-14730 | False | 83.0 | 21 | 145753 | 0.0 | 712 |
| autobuild | django__django-14752 | False | 43.8 | 10 | 50100 | 0.0 | 984 |
| autobuild | django__django-14787 | False | 168.8 | 15 | 57083 | 0.0 | 0 |
| autobuild | django__django-14855 | False | 54.8 | 21 | 133123 | 0.0 | 698 |
| autobuild | django__django-14915 | True | 20.5 | 9 | 46384 | 0.0 | 402 |
| autobuild | django__django-14997 | False | 40.0 | 22 | 210119 | 0.0 | 0 |
| autobuild | django__django-14999 | False | 63.5 | 23 | 136930 | 0.0 | 1400 |
| autobuild | django__django-15061 | False | 43.8 | 22 | 170089 | 0.0 | 422 |
| autobuild | django__django-15202 | False | 46.7 | 23 | 146329 | 0.0 | 767 |
| autobuild | django__django-15213 | False | 75.9 | 24 | 131610 | 0.0 | 0 |
| autobuild | django__django-15252 | False | 73.9 | 25 | 144559 | 0.0 | 1634 |
| autobuild | django__django-15320 | True | 32.9 | 13 | 97332 | 0.0 | 621 |
| autobuild | django__django-15347 | False | 25.7 | 10 | 62300 | 0.0 | 711 |
| autobuild | django__django-15388 | True | 99.5 | 23 | 156020 | 0.0 | 771 |
| autobuild | django__django-15400 | False | 110.9 | 14 | 77542 | 0.0 | 0 |
| autobuild t2 | django__django-15400 | False | 111.8 | 17 | 71328 | 0.0 | 1317 |
| autobuild | django__django-15498 | False | 44.3 | 23 | 159408 | 0.0 | 492 |
| autobuild | django__django-15695 | False | 50.0 | 21 | 137211 | 0.0 | 871 |
| autobuild | django__django-15738 | False | 60.7 | 25 | 62110 | 0.0 | 571 |
| autobuild | django__django-15781 | False | 108.7 | 24 | 80277 | 0.0 | 469 |
| autobuild | django__django-15789 | False | 54.9 | 24 | 111717 | 0.0 | 1703 |
| autobuild | django__django-15790 | False | 54.0 | 22 | 129872 | 0.0 | 945 |
| autobuild | django__django-15814 | False | 58.8 | 20 | 161266 | 0.0 | 705 |
| autobuild | django__django-15819 | False | 120.9 | 18 | 107490 | 0.0 | 0 |
| autobuild | django__django-15851 | True | 55.4 | 36 | 129932 | 0.0 | 530 |
| autobuild | django__django-15902 | False | 77.2 | 25 | 153820 | 0.0 | 468 |
| autobuild | django__django-15996 | False | 98.5 | 19 | 93641 | 0.0 | 0 |
| autobuild | django__django-16041 | False | 62.1 | 21 | 161493 | 0.0 | 1327 |
| autobuild | django__django-16046 | False | 53.3 | 22 | 141833 | 0.0 | 528 |
| autobuild t2 | django__django-16046 | True | 75.7 | 25 | 127253 | 0.0 | 445 |
| autobuild | django__django-16139 | True | 74.2 | 22 | 149009 | 0.0 | 735 |
| autobuild | django__django-16229 | False | 232.0 | 12 | 66003 | 0.0 | 0 |
| autobuild | django__django-16255 | False | 56.7 | 21 | 158136 | 0.0 | 600 |
| autobuild | django__django-16379 | False | 67.1 | 14 | 99749 | 0.0 | 964 |
| autobuild | django__django-16400 | False | 78.2 | 24 | 125233 | 0.0 | 0 |
| autobuild | django__django-16408 | False | 38.6 | 24 | 145482 | 0.0 | 800 |
| autobuild | django__django-16527 | False | 32.8 | 22 | 138573 | 0.0 | 549 |
| autobuild | django__django-16595 | False | 36.2 | 21 | 147494 | 0.0 | 784 |
| autobuild | django__django-16816 | False | 157.1 | 14 | 89076 | 0.0 | 148 |
| autobuild | django__django-16820 | False | 76.7 | 20 | 102208 | 0.0 | 448 |
| autobuild | django__django-16873 | True | 78.9 | 20 | 122849 | 0.0 | 1212 |
| autobuild | django__django-16910 | False | 65.8 | 21 | 105266 | 0.0 | 1170 |
| autobuild | django__django-17051 | True | 29.1 | 20 | 143705 | 0.0 | 1496 |
| autobuild | django__django-17087 | True | 40.0 | 23 | 145237 | 0.0 | 616 |
| autobuild t2 | django__django-17087 | True | 37.5 | 21 | 138967 | 0.0 | 616 |
| autobuild t3 | django__django-17087 | True | 51.4 | 21 | 146664 | 0.0 | 616 |
| autobuild | matplotlib__matplotlib-25498 | None | None | None | 0 | None | None |
| autobuild | matplotlib__matplotlib-26011 | None | None | None | 0 | None | None |
| autobuild | mwaskom__seaborn-3407 | False | 316.2 | 21 | 143544 | 0.0 | 618 |
| autobuild | pallets__flask-5063 | False | 75.6 | 19 | 87502 | 0.0 | 0 |
| autobuild | psf__requests-3362 | False | 80.9 | 20 | 108389 | 0.0 | 0 |
| autobuild | pylint-dev__pylint-5859 | True | 94.5 | 26 | 84242 | 0.0 | 652 |
| autobuild | pylint-dev__pylint-6506 | False | 71.5 | 25 | 134361 | 0.0 | 1409 |
| autobuild | pylint-dev__pylint-7080 | False | 40.5 | 23 | 276064 | 0.0 | 839 |
| autobuild | pylint-dev__pylint-7114 | False | 52.3 | 13 | 62375 | 0.0 | 0 |
| autobuild | pylint-dev__pylint-7228 | False | 33.6 | 24 | 104137 | 0.0 | 2371 |
| autobuild | pylint-dev__pylint-7993 | True | 104.6 | 18 | 108866 | 0.0 | 4630 |
| autobuild t2 | pylint-dev__pylint-7993 | True | 57.5 | 19 | 98559 | 0.0 | 2757 |
| autobuild t3 | pylint-dev__pylint-7993 | True | 85.3 | 18 | 95214 | 0.0 | 3465 |
| autobuild | pytest-dev__pytest-11143 | False | 50.8 | 20 | 137943 | 0.0 | 557 |
| autobuild | pytest-dev__pytest-11148 | False | 138.6 | 11 | 105961 | 0.0 | 0 |
| autobuild t2 | pytest-dev__pytest-11148 | False | 152.2 | 11 | 90934 | 0.0 | 0 |
| autobuild | pytest-dev__pytest-7432 | False | 83.8 | 14 | 73101 | 0.0 | 1040 |
| autobuild | pytest-dev__pytest-8365 | False | 92.3 | 24 | 155407 | 0.0 | 417 |
| autobuild | pytest-dev__pytest-8906 | False | 70.4 | 21 | 108999 | 0.0 | 1767 |
| autobuild | pytest-dev__pytest-9359 | False | 50.2 | 16 | 121509 | 0.0 | 1582 |
| autobuild | scikit-learn__scikit-learn-25747 | None | None | None | 0 | None | None |
| autobuild | sphinx-doc__sphinx-10325 | True | 39.6 | 26 | 161513 | 0.0 | 1347 |
| autobuild | sphinx-doc__sphinx-10451 | True | 52.3 | 21 | 134306 | 0.0 | 1203 |
| autobuild | sphinx-doc__sphinx-11445 | True | 80.1 | 22 | 107417 | 0.0 | 451 |
| autobuild | sphinx-doc__sphinx-7738 | False | 600.1 | 0 | 0 | 0 | 0 |
| autobuild | sphinx-doc__sphinx-7975 | False | 80.9 | 20 | 118124 | 0.0 | 913 |
| autobuild | sphinx-doc__sphinx-8273 | False | 61.5 | 21 | 103599 | 0.0 | 1109 |
| autobuild | sphinx-doc__sphinx-8282 | False | 53.6 | 22 | 143283 | 0.0 | 1803 |
| autobuild | sphinx-doc__sphinx-8435 | False | 49.1 | 21 | 144548 | 0.0 | 1321 |
| autobuild | sphinx-doc__sphinx-8474 | False | 62.3 | 21 | 163812 | 0.0 | 0 |
| autobuild | sphinx-doc__sphinx-8506 | False | 192.5 | 19 | 101203 | 0.0 | 0 |
| autobuild | sphinx-doc__sphinx-8595 | False | 45.4 | 20 | 140147 | 0.0 | 638 |
| autobuild | sphinx-doc__sphinx-8627 | False | 73.7 | 23 | 127425 | 0.0 | 4095 |
| autobuild | sphinx-doc__sphinx-8713 | True | 47.1 | 20 | 122316 | 0.0 | 952 |
| autobuild t2 | sphinx-doc__sphinx-8713 | False | 43.4 | 20 | 120809 | 0.0 | 952 |
| autobuild t3 | sphinx-doc__sphinx-8713 | False | 41.0 | 20 | 119446 | 0.0 | 952 |
| autobuild | sphinx-doc__sphinx-8721 | False | 79.8 | 21 | 128570 | 0.0 | 607 |
| autobuild | sphinx-doc__sphinx-8801 | False | 29.9 | 21 | 163676 | 0.0 | 680 |
| autobuild | sympy__sympy-18532 | True | 85.5 | 19 | 83921 | 0.0 | 937 |
| autobuild | sympy__sympy-18621 | True | 132.1 | 19 | 133160 | 0.0 | 594 |
| autobuild | sympy__sympy-18698 | False | 59.0 | 22 | 125363 | 0.0 | 0 |
| autobuild | sympy__sympy-18835 | True | 70.9 | 18 | 82541 | 0.0 | 1728 |
| autobuild | sympy__sympy-19007 | False | 55.5 | 23 | 126508 | 0.0 | 2019 |
| autobuild | sympy__sympy-19254 | True | 106.8 | 22 | 97580 | 0.0 | 2720 |
| autobuild | sympy__sympy-19487 | True | 99.6 | 21 | 111571 | 0.0 | 623 |
| autobuild t2 | sympy__sympy-19487 | True | 95.7 | 19 | 134755 | 0.0 | 591 |
| autobuild t3 | sympy__sympy-19487 | True | 79.1 | 21 | 125049 | 0.0 | 582 |
| autobuild | sympy__sympy-20049 | False | 146.9 | 20 | 146803 | 0.0 | 2441 |
| autobuild | sympy__sympy-20154 | True | 49.3 | 16 | 97059 | 0.0 | 1774 |
| autobuild | sympy__sympy-20212 | True | 86.3 | 21 | 98183 | 0.0 | 837 |
| autobuild | sympy__sympy-20322 | False | 77.1 | 22 | 145418 | 0.0 | 0 |
| autobuild t2 | sympy__sympy-20322 | False | 74.1 | 21 | 134652 | 0.0 | 0 |
| autobuild t3 | sympy__sympy-20322 | False | 74.7 | 20 | 143257 | 0.0 | 0 |
| autobuild | sympy__sympy-20442 | True | 52.3 | 22 | 161384 | 0.0 | 502 |
| autobuild | sympy__sympy-20590 | True | 45.0 | 21 | 112189 | 0.0 | 476 |
| autobuild | sympy__sympy-20639 | False | 83.5 | 19 | 103142 | 0.0 | 0 |
| autobuild t2 | sympy__sympy-20639 | False | 88.5 | 19 | 114311 | 0.0 | 796 |
| autobuild t3 | sympy__sympy-20639 | False | 97.9 | 16 | 108176 | 0.0 | 0 |
| autobuild | sympy__sympy-21055 | True | 98.3 | 20 | 98575 | 0.0 | 2185 |
| autobuild | sympy__sympy-21171 | False | 225.1 | 17 | 163828 | 0.0 | 743 |
| autobuild t2 | sympy__sympy-21171 | False | 215.6 | 23 | 213118 | 0.0 | 743 |
| autobuild | sympy__sympy-21379 | True | 144.0 | 19 | 129607 | 0.0 | 870 |
| autobuild | sympy__sympy-21612 | False | 40.8 | 21 | 134607 | 0.0 | 0 |
| autobuild | sympy__sympy-21614 | True | 308.6 | 24 | 126272 | 0.0 | 410 |
| autobuild | sympy__sympy-21627 | True | 84.4 | 21 | 171117 | 0.0 | 742 |
| autobuild | sympy__sympy-21847 | True | 60.4 | 12 | 88850 | 0.0 | 1471 |
| autobuild | sympy__sympy-22005 | True | 72.9 | 20 | 93324 | 0.0 | 594 |
| autobuild | sympy__sympy-22714 | True | 60.0 | 11 | 63197 | 0.0 | 703 |
| autobuild | sympy__sympy-22840 | False | 52.3 | 21 | 156366 | 0.0 | 503 |
| autobuild | sympy__sympy-23117 | True | 44.5 | 21 | 147536 | 0.0 | 1510 |
| autobuild | sympy__sympy-23191 | False | 61.5 | 22 | 128117 | 0.0 | 0 |
| autobuild | sympy__sympy-23262 | True | 67.2 | 22 | 141391 | 0.0 | 627 |
| autobuild | sympy__sympy-24066 | False | 93.4 | 18 | 75323 | 0.0 | 0 |
| autobuild | sympy__sympy-24102 | False | 53.8 | 21 | 135837 | 0.0 | 468 |
| autobuild | sympy__sympy-24152 | True | 93.9 | 8 | 51669 | 0.0 | 932 |
| autobuild | sympy__sympy-24213 | True | 39.8 | 20 | 144931 | 0.0 | 691 |
| autobuild t2 | sympy__sympy-24213 | True | 40.7 | 20 | 154411 | 0.0 | 1210 |
| autobuild t3 | sympy__sympy-24213 | True | 46.6 | 20 | 142352 | 0.0 | 691 |
| autobuild | sympy__sympy-24909 | False | 89.6 | 19 | 103060 | 0.0 | 1607 |
| autobuild t2 | sympy__sympy-24909 | False | 52.8 | 24 | 137225 | 0.0 | 1575 |
| codex | django__django-11797 | False | 55.8 | 0 | 587908 | 0 | 0 |
| codex | django__django-11815 | True | 51.7 | 0 | 369218 | 0 | 775 |
| codex | django__django-11848 | True | 25.9 | 0 | 145866 | 0 | 905 |
| codex t2 | django__django-11848 | True | 47.7 | 0 | 165605 | 0 | 905 |
| codex | django__django-11905 | False | 110.5 | 0 | 1034806 | 0 | 5223 |
| codex | django__django-11910 | False | 185.9 | 0 | 1379096 | 0 | 972 |
| codex | django__django-11964 | True | 95.7 | 0 | 342572 | 0 | 612 |
| codex | django__django-11999 | False | 76.1 | 0 | 262793 | 0 | 0 |
| codex | django__django-12113 | False | 38.6 | 0 | 157228 | 0 | 749 |
| codex | django__django-12125 | False | 118.5 | 0 | 981064 | 0 | 0 |
| codex | django__django-12184 | True | 46.7 | 0 | 221557 | 0 | 733 |
| codex | django__django-12284 | False | 17.3 | 0 | 105969 | 0 | 0 |
| codex | django__django-12286 | True | 121.9 | 0 | 1062777 | 0 | 955 |
| codex | django__django-12308 | True | 86.0 | 0 | 735133 | 0 | 904 |
| codex t2 | django__django-12308 | True | 68.3 | 0 | 671497 | 0 | 720 |
| codex t3 | django__django-12308 | True | 55.7 | 0 | 352028 | 0 | 720 |
| codex | django__django-12453 | False | 52.9 | 0 | 374435 | 0 | 0 |
| codex t2 | django__django-12453 | True | 99.9 | 0 | 927410 | 0 | 3645 |
| codex t3 | django__django-12453 | False | 36.2 | 0 | 337932 | 0 | 0 |
| codex | django__django-12470 | False | 80.7 | 0 | 572357 | 0 | 1093 |
| codex | django__django-12497 | True | 21.6 | 0 | 162054 | 0 | 1393 |
| codex | django__django-12589 | False | 129.1 | 0 | 995460 | 0 | 0 |
| codex | django__django-12700 | False | 4.7 | 0 | 27578 | 0 | 0 |
| codex t2 | django__django-12700 | True | 43.0 | 0 | 183183 | 0 | 707 |
| codex t3 | django__django-12700 | True | 23.0 | 0 | 110087 | 0 | 707 |
| codex | django__django-12708 | False | 36.3 | 0 | 394153 | 0 | 0 |
| codex t2 | django__django-12708 | False | 41.5 | 0 | 574814 | 0 | 0 |
| codex t3 | django__django-12708 | True | 90.9 | 0 | 1130203 | 0 | 839 |
| codex | django__django-12747 | True | 49.4 | 0 | 355796 | 0 | 1070 |
| codex | django__django-12856 | True | 95.9 | 0 | 1287039 | 0 | 2326 |
| codex t2 | django__django-12856 | False | 104.5 | 0 | 1122592 | 0 | 753 |
| codex t3 | django__django-12856 | True | 50.2 | 0 | 517509 | 0 | 5139 |
| codex | django__django-12908 | False | 5.3 | 0 | 26103 | 0 | 0 |
| codex t2 | django__django-12908 | True | 45.0 | 0 | 285868 | 0 | 514 |
| codex t3 | django__django-12908 | True | 59.0 | 0 | 437328 | 0 | 514 |
| codex | django__django-12915 | False | 5.5 | 0 | 31573 | 0 | 0 |
| codex | django__django-12983 | False | 12.8 | 0 | 51086 | 0 | 0 |
| codex t2 | django__django-12983 | False | 34.6 | 0 | 185227 | 0 | 0 |
| codex t3 | django__django-12983 | True | 23.6 | 0 | 116943 | 0 | 1235 |
| codex | django__django-13028 | False | 54.5 | 0 | 240662 | 0 | 705 |
| codex | django__django-13033 | False | 73.5 | 0 | 851194 | 0 | 0 |
| codex | django__django-13158 | True | 103.1 | 0 | 1189448 | 0 | 972 |
| codex | django__django-13220 | False | 72.0 | 0 | 183097 | 0 | 0 |
| codex | django__django-13230 | True | 51.1 | 0 | 523074 | 0 | 645 |
| codex | django__django-13265 | False | 41.9 | 0 | 342247 | 0 | 0 |
| codex | django__django-13315 | False | 92.0 | 0 | 866357 | 0 | 1222 |
| codex | django__django-13401 | False | 57.5 | 0 | 461358 | 0 | 0 |
| codex | django__django-13447 | False | 30.5 | 0 | 261331 | 0 | 3005 |
| codex | django__django-13448 | True | 69.7 | 0 | 705249 | 0 | 7912 |
| codex t2 | django__django-13448 | False | 67.4 | 0 | 389829 | 0 | 0 |
| codex t3 | django__django-13448 | True | 72.4 | 0 | 662719 | 0 | 2493 |
| codex | django__django-13551 | False | 6.0 | 0 | 35919 | 0 | 0 |
| codex | django__django-13590 | True | 59.6 | 0 | 272128 | 0 | 825 |
| codex | django__django-13658 | False | 4.5 | 0 | 17983 | 0 | 0 |
| codex t2 | django__django-13658 | False | 12.9 | 0 | 97733 | 0 | 0 |
| codex t3 | django__django-13658 | True | 61.8 | 0 | 465319 | 0 | 896 |
| codex | django__django-13660 | False | 25.1 | 0 | 119387 | 0 | 0 |
| codex | django__django-13710 | False | 45.7 | 0 | 372768 | 0 | 5589 |
| codex | django__django-13757 | True | 28.8 | 0 | 299032 | 0 | 1457 |
| codex t2 | django__django-13757 | True | 67.7 | 0 | 582646 | 0 | 2540 |
| codex t3 | django__django-13757 | False | 28.2 | 0 | 162129 | 0 | 0 |
| codex | django__django-13768 | True | 57.7 | 0 | 509766 | 0 | 3185 |
| codex t2 | django__django-13768 | True | 26.2 | 0 | 202987 | 0 | 3108 |
| codex t3 | django__django-13768 | False | 4.7 | 0 | 27389 | 0 | 0 |
| codex | django__django-13925 | False | 93.8 | 0 | 534064 | 0 | 0 |
| codex t2 | django__django-13925 | False | 37.1 | 0 | 312821 | 0 | 0 |
| codex t3 | django__django-13925 | False | 50.2 | 0 | 382860 | 0 | 0 |
| codex | django__django-13933 | True | 37.7 | 0 | 296540 | 0 | 732 |
| codex | django__django-13964 | False | 41.5 | 0 | 302132 | 0 | 0 |
| codex | django__django-14016 | False | 51.1 | 0 | 200302 | 0 | 481 |
| codex | django__django-14017 | True | 150.0 | 0 | 1527988 | 0 | 2406 |
| codex t2 | django__django-14017 | True | 73.4 | 0 | 700749 | 0 | 610 |
| codex t3 | django__django-14017 | False | 82.0 | 0 | 472167 | 0 | 0 |
| codex | django__django-14155 | False | 31.2 | 0 | 215156 | 0 | 0 |
| codex | django__django-14238 | False | 31.3 | 0 | 168903 | 0 | 651 |
| codex | django__django-14382 | False | 38.9 | 0 | 219912 | 0 | 849 |
| codex | django__django-14411 | False | 57.2 | 0 | 353723 | 0 | 456 |
| codex | django__django-14534 | False | 7.1 | 0 | 38414 | 0 | 0 |
| codex | django__django-14580 | False | 40.8 | 0 | 339482 | 0 | 0 |
| codex t2 | django__django-14580 | False | 13.7 | 0 | 99267 | 0 | 0 |
| codex | django__django-14608 | False | 52.4 | 0 | 617367 | 0 | 2734 |
| codex | django__django-14667 | False | 53.9 | 0 | 485746 | 0 | 0 |
| codex | django__django-14730 | False | 56.2 | 0 | 727044 | 0 | 892 |
| codex | django__django-14752 | False | 19.2 | 0 | 173066 | 0 | 1502 |
| codex | django__django-14787 | False | 62.2 | 0 | 498916 | 0 | 725 |
| codex | django__django-14855 | False | 49.5 | 0 | 491935 | 0 | 3929 |
| codex | django__django-14915 | True | 38.1 | 0 | 160935 | 0 | 447 |
| codex | django__django-14997 | False | 49.1 | 0 | 636525 | 0 | 0 |
| codex | django__django-14999 | False | 87.2 | 0 | 804049 | 0 | 0 |
| codex | django__django-15061 | False | 20.5 | 0 | 141903 | 0 | 422 |
| codex | django__django-15202 | False | 38.1 | 0 | 264480 | 0 | 0 |
| codex | django__django-15213 | False | 59.6 | 0 | 595358 | 0 | 0 |
| codex | django__django-15252 | False | 32.9 | 0 | 289811 | 0 | 830 |
| codex | django__django-15320 | True | 76.4 | 0 | 611266 | 0 | 621 |
| codex | django__django-15347 | False | 34.8 | 0 | 245395 | 0 | 711 |
| codex | django__django-15388 | True | 36.8 | 0 | 328913 | 0 | 1584 |
| codex | django__django-15400 | True | 31.5 | 0 | 267506 | 0 | 1594 |
| codex t2 | django__django-15400 | True | 63.4 | 0 | 438406 | 0 | 1594 |
| codex | django__django-15498 | False | 23.9 | 0 | 182664 | 0 | 492 |
| codex | django__django-15695 | False | 90.4 | 0 | 532189 | 0 | 1668 |
| codex | django__django-15738 | False | 49.6 | 0 | 625913 | 0 | 0 |
| codex | django__django-15781 | False | 5.6 | 0 | 29486 | 0 | 0 |
| codex | django__django-15789 | False | 40.2 | 0 | 429081 | 0 | 3704 |
| codex | django__django-15790 | False | 36.5 | 0 | 215275 | 0 | 1407 |
| codex | django__django-15814 | False | 109.4 | 0 | 405957 | 0 | 0 |
| codex | django__django-15819 | False | 35.7 | 0 | 351827 | 0 | 3022 |
| codex | django__django-15851 | True | 32.3 | 0 | 218785 | 0 | 530 |
| codex | django__django-15902 | False | 40.8 | 0 | 337945 | 0 | 0 |
| codex | django__django-15996 | False | 80.3 | 0 | 274578 | 0 | 0 |
| codex | django__django-16041 | False | 17.9 | 0 | 120550 | 0 | 904 |
| codex | django__django-16046 | True | 43.2 | 0 | 393920 | 0 | 1067 |
| codex t2 | django__django-16046 | True | 56.6 | 0 | 475579 | 0 | 1067 |
| codex | django__django-16139 | True | 25.4 | 0 | 249550 | 0 | 735 |
| codex | django__django-16229 | False | 66.6 | 0 | 733771 | 0 | 0 |
| codex | django__django-16255 | False | 39.8 | 0 | 280316 | 0 | 560 |
| codex | django__django-16379 | False | 36.7 | 0 | 199667 | 0 | 629 |
| codex | django__django-16400 | False | 49.5 | 0 | 475837 | 0 | 0 |
| codex | django__django-16408 | True | 120.2 | 0 | 1306519 | 0 | 2425 |
| codex | django__django-16527 | False | 46.2 | 0 | 346150 | 0 | 3360 |
| codex | django__django-16595 | False | 23.4 | 0 | 184772 | 0 | 0 |
| codex | django__django-16816 | False | 62.7 | 0 | 363615 | 0 | 6617 |
| codex | django__django-16820 | False | 7.6 | 0 | 27440 | 0 | 0 |
| codex | django__django-16873 | True | 110.6 | 0 | 480971 | 0 | 2634 |
| codex | django__django-16910 | False | 84.3 | 0 | 785454 | 0 | 0 |
| codex | django__django-17051 | False | 5.2 | 0 | 27908 | 0 | 0 |
| codex | django__django-17087 | False | 46.9 | 0 | 315406 | 0 | 0 |
| codex t2 | django__django-17087 | True | 33.7 | 0 | 327774 | 0 | 616 |
| codex t3 | django__django-17087 | True | 47.3 | 0 | 296871 | 0 | 616 |
| codex | matplotlib__matplotlib-25498 | None | None | None | 0 | None | None |
| codex | matplotlib__matplotlib-26011 | None | None | None | 0 | None | None |
| codex | mwaskom__seaborn-3407 | False | 36.7 | 0 | 146992 | 0 | 0 |
| codex | pallets__flask-5063 | False | 19.8 | 0 | 153397 | 0 | 0 |
| codex | pylint-dev__pylint-5859 | True | 41.3 | 0 | 210548 | 0 | 666 |
| codex | pylint-dev__pylint-6506 | True | 70.3 | 0 | 443524 | 0 | 717 |
| codex | pylint-dev__pylint-7080 | False | 67.5 | 0 | 696946 | 0 | 0 |
| codex | pylint-dev__pylint-7114 | False | 97.0 | 0 | 1021772 | 0 | 0 |
| codex | pylint-dev__pylint-7228 | True | 60.7 | 0 | 668072 | 0 | 1898 |
| codex | pylint-dev__pylint-7993 | True | 61.7 | 0 | 357138 | 0 | 584 |
| codex t2 | pylint-dev__pylint-7993 | False | 35.8 | 0 | 196407 | 0 | 0 |
| codex t3 | pylint-dev__pylint-7993 | False | 42.5 | 0 | 190145 | 0 | 0 |
| codex | pytest-dev__pytest-11143 | False | 49.7 | 0 | 248142 | 0 | 0 |
| codex | pytest-dev__pytest-11148 | False | 42.2 | 0 | 335863 | 0 | 0 |
| codex t2 | pytest-dev__pytest-11148 | False | 33.8 | 0 | 219400 | 0 | 0 |
| codex | pytest-dev__pytest-7432 | False | 42.5 | 0 | 168030 | 0 | 0 |
| codex | pytest-dev__pytest-8365 | False | 26.8 | 0 | 247675 | 0 | 2338 |
| codex | pytest-dev__pytest-8906 | False | 35.8 | 0 | 297616 | 0 | 1791 |
| codex | pytest-dev__pytest-9359 | False | 65.0 | 0 | 422201 | 0 | 941 |
| codex | scikit-learn__scikit-learn-25747 | None | None | None | 0 | None | None |
| codex | sphinx-doc__sphinx-10325 | True | 102.7 | 0 | 931271 | 0 | 1462 |
| codex | sphinx-doc__sphinx-10451 | True | 63.4 | 0 | 587106 | 0 | 1652 |
| codex | sphinx-doc__sphinx-11445 | False | 26.9 | 0 | 141962 | 0 | 0 |
| codex | sphinx-doc__sphinx-7738 | False | 31.1 | 0 | 269815 | 0 | 0 |
| codex | sphinx-doc__sphinx-7975 | False | 65.0 | 0 | 423834 | 0 | 0 |
| codex | sphinx-doc__sphinx-8273 | False | 77.2 | 0 | 614048 | 0 | 2360 |
| codex | sphinx-doc__sphinx-8282 | False | 120.3 | 0 | 1257226 | 0 | 1849 |
| codex | sphinx-doc__sphinx-8435 | False | 109.8 | 0 | 1152505 | 0 | 1347 |
| codex | sphinx-doc__sphinx-8474 | False | 84.1 | 0 | 835130 | 0 | 657 |
| codex | sphinx-doc__sphinx-8506 | False | 23.2 | 0 | 126404 | 0 | 0 |
| codex | sphinx-doc__sphinx-8595 | False | 5.8 | 0 | 30098 | 0 | 0 |
| codex | sphinx-doc__sphinx-8627 | False | 59.8 | 0 | 698871 | 0 | 1147 |
| codex | sphinx-doc__sphinx-8713 | False | 77.8 | 0 | 520091 | 0 | 952 |
| codex t2 | sphinx-doc__sphinx-8713 | False | 59.6 | 0 | 449664 | 0 | 0 |
| codex t3 | sphinx-doc__sphinx-8713 | False | 59.7 | 0 | 272574 | 0 | 952 |
| codex | sphinx-doc__sphinx-8721 | False | 106.7 | 0 | 1122449 | 0 | 607 |
| codex | sphinx-doc__sphinx-8801 | False | 119.1 | 0 | 866487 | 0 | 0 |
| codex | sympy__sympy-18532 | True | 127.7 | 0 | 873064 | 0 | 2024 |
| codex | sympy__sympy-18621 | True | 113.1 | 0 | 667930 | 0 | 594 |
| codex | sympy__sympy-18698 | False | 104.6 | 0 | 593380 | 0 | 0 |
| codex | sympy__sympy-18835 | True | 87.3 | 0 | 260079 | 0 | 2322 |
| codex | sympy__sympy-19007 | False | 90.5 | 0 | 561415 | 0 | 0 |
| codex | sympy__sympy-19254 | True | 76.9 | 0 | 712264 | 0 | 3542 |
| codex | sympy__sympy-19487 | False | 15.6 | 0 | 41725 | 0 | 0 |
| codex t2 | sympy__sympy-19487 | True | 47.8 | 0 | 266984 | 0 | 620 |
| codex t3 | sympy__sympy-19487 | True | 41.3 | 0 | 299346 | 0 | 2061 |
| codex | sympy__sympy-20049 | False | 136.4 | 0 | 763622 | 0 | 0 |
| codex | sympy__sympy-20154 | True | 54.7 | 0 | 333977 | 0 | 3980 |
| codex | sympy__sympy-20212 | False | 124.1 | 0 | 1254233 | 0 | 0 |
| codex | sympy__sympy-20322 | True | 133.2 | 0 | 1080117 | 0 | 4973 |
| codex t2 | sympy__sympy-20322 | False | 92.5 | 0 | 456599 | 0 | 0 |
| codex t3 | sympy__sympy-20322 | False | 92.8 | 0 | 496597 | 0 | 0 |
| codex | sympy__sympy-20442 | True | 94.8 | 0 | 562887 | 0 | 1061 |
| codex | sympy__sympy-20590 | True | 65.1 | 0 | 405281 | 0 | 1143 |
| codex | sympy__sympy-20639 | True | 110.8 | 0 | 651378 | 0 | 2489 |
| codex t2 | sympy__sympy-20639 | False | 11.0 | 0 | 58323 | 0 | 0 |
| codex t3 | sympy__sympy-20639 | False | 59.3 | 0 | 303511 | 0 | 0 |
| codex | sympy__sympy-21055 | True | 33.5 | 0 | 240021 | 0 | 2113 |
| codex | sympy__sympy-21171 | True | 75.7 | 0 | 613957 | 0 | 1924 |
| codex t2 | sympy__sympy-21171 | False | 25.7 | 0 | 228152 | 0 | 0 |
| codex | sympy__sympy-21379 | True | 117.0 | 0 | 1112350 | 0 | 1043 |
| codex | sympy__sympy-21612 | False | 6.0 | 0 | 29100 | 0 | 0 |
| codex | sympy__sympy-21614 | True | 88.3 | 0 | 971741 | 0 | 1530 |
| codex | sympy__sympy-21627 | False | 21.8 | 0 | 164460 | 0 | 0 |
| codex | sympy__sympy-21847 | False | 33.3 | 0 | 147120 | 0 | 0 |
| codex | sympy__sympy-22005 | True | 39.9 | 0 | 200074 | 0 | 601 |
| codex | sympy__sympy-22714 | True | 56.3 | 0 | 335224 | 0 | 705 |
| codex | sympy__sympy-22840 | True | 95.5 | 0 | 580667 | 0 | 1032 |
| codex | sympy__sympy-23117 | False | 100.7 | 0 | 524647 | 0 | 0 |
| codex | sympy__sympy-23191 | False | 75.0 | 0 | 403918 | 0 | 0 |
| codex | sympy__sympy-23262 | True | 103.7 | 0 | 1215810 | 0 | 936 |
| codex | sympy__sympy-24066 | True | 53.0 | 0 | 280773 | 0 | 919 |
| codex | sympy__sympy-24102 | False | 152.3 | 0 | 836647 | 0 | 0 |
| codex | sympy__sympy-24152 | False | 85.9 | 0 | 268294 | 0 | 0 |
| codex | sympy__sympy-24213 | False | 54.6 | 0 | 483103 | 0 | 0 |
| codex t2 | sympy__sympy-24213 | True | 109.9 | 0 | 973628 | 0 | 2396 |
| codex t3 | sympy__sympy-24213 | False | 40.3 | 0 | 306591 | 0 | 0 |
| codex | sympy__sympy-24909 | True | 62.9 | 0 | 451311 | 0 | 1054 |
| codex t2 | sympy__sympy-24909 | True | 88.7 | 0 | 635463 | 0 | 1166 |
| autobuild | django__django-11742 | False | 133.1 | 23 | 123914 | 0.0 | 1374 |
| autobuild | django__django-11630 | False | 99.7 | 22 | 123594 | 0.0 | 1696 |
| autobuild | django__django-11620 | False | 72.8 | 23 | 204695 | 0.0 | 0 |
| autobuild | django__django-11583 | True | 148.5 | 20 | 166330 | 0.0 | 1174 |
| autobuild | django__django-11564 | False | 261.2 | 19 | 56608 | 0.0 | 0 |
| autobuild | django__django-11422 | True | 76.3 | 21 | 160222 | 0.0 | 1186 |
| autobuild | django__django-11283 | False | 73.0 | 22 | 91108 | 0.0 | 671 |
| autobuild | django__django-11179 | True | 57.1 | 19 | 128608 | 0.0 | 614 |
| autobuild | django__django-11133 | False | 80.3 | 20 | 136576 | 0.0 | 1072 |
| autobuild | django__django-11099 | True | 20.5 | 13 | 61241 | 0.0 | 901 |
| autobuild | django__django-11049 | True | 36.2 | 21 | 134656 | 0.0 | 566 |
| autobuild | django__django-11039 | True | 22.9 | 15 | 94281 | 0.0 | 2139 |
| autobuild | sympy__sympy-18199 | False | 55.6 | 15 | 84788 | 0.0 | 790 |
| autobuild | sphinx-doc__sphinx-7686 | False | 600.1 | 0 | 0 | 0 | 2040 |
| autobuild | django__django-11019 | False | 154.2 | 16 | 58474 | 0.0 | 324 |
| autobuild | sphinx-doc__sphinx-7686 | False | 84.8 | 20 | 96287 | 0.0 | 153 |
| codex | django__django-11742 | True | 67.9 | 0 | 644534 | 0 | 2596 |
| codex | django__django-11630 | True | 32.1 | 0 | 249357 | 0 | 6342 |
| codex | django__django-11620 | False | 44.3 | 0 | 414445 | 0 | 0 |
| codex | django__django-11583 | False | 4.9 | 0 | 31128 | 0 | 0 |
| codex | django__django-11564 | False | 74.9 | 0 | 931296 | 0 | 0 |
| codex | django__django-11422 | True | 45.4 | 0 | 280141 | 0 | 1271 |
| codex | django__django-11283 | True | 75.8 | 0 | 470097 | 0 | 3880 |
| codex | django__django-11179 | False | 38.6 | 0 | 227729 | 0 | 1472 |
| codex | django__django-11133 | False | 51.7 | 0 | 344272 | 0 | 1106 |
| codex | django__django-11099 | True | 10.3 | 0 | 55042 | 0 | 901 |
| codex | django__django-11049 | True | 31.3 | 0 | 211619 | 0 | 1138 |
| codex | django__django-11039 | True | 37.1 | 0 | 203815 | 0 | 2189 |
| codex | sympy__sympy-18199 | False | 40.4 | 0 | 240212 | 0 | 537 |
| codex | sphinx-doc__sphinx-7686 | False | 119.7 | 0 | 860703 | 0 | 0 |
| codex | django__django-11019 | False | 82.2 | 0 | 717553 | 0 | 19705 |
| autobuild t2 | django__django-11742 | False | 93.8 | 21 | 97078 | 0.0 | 422 |
| autobuild t2 | django__django-11630 | False | 83.4 | 23 | 123721 | 0.0 | 1696 |
| autobuild t2 | django__django-11583 | True | 112.6 | 20 | 169957 | 0.0 | 1721 |
| autobuild t2 | django__django-11283 | False | 152.3 | 22 | 60057 | 0.0 | 1136 |
| autobuild t2 | django__django-11179 | True | 67.4 | 21 | 129629 | 0.0 | 614 |
| codex t2 | django__django-11742 | True | 54.5 | 0 | 454700 | 0 | 4163 |
| codex t2 | django__django-11630 | True | 54.0 | 0 | 467932 | 0 | 2656 |
| codex t2 | django__django-11583 | True | 46.8 | 0 | 396324 | 0 | 1173 |
| codex t2 | django__django-11283 | False | 51.0 | 0 | 392508 | 0 | 0 |
| codex t2 | django__django-11179 | True | 120.6 | 0 | 587543 | 0 | 657 |
| autobuild t3 | django__django-11742 | False | 141.8 | 20 | 74117 | 0.0 | 0 |
| autobuild t3 | django__django-11630 | False | 173.6 | 21 | 60023 | 0.0 | 467 |
| autobuild t3 | django__django-11583 | True | 103.5 | 19 | 162917 | 0.0 | 1828 |
| autobuild t3 | django__django-11283 | False | 101.9 | 24 | 134867 | 0.0 | 3540 |
| autobuild t3 | django__django-11179 | True | 41.1 | 14 | 76426 | 0.0 | 614 |
| codex t3 | django__django-11742 | True | 40.3 | 0 | 281478 | 0 | 2598 |
| codex t3 | django__django-11630 | True | 37.3 | 0 | 289571 | 0 | 6139 |
| codex t3 | django__django-11583 | True | 66.8 | 0 | 625943 | 0 | 2621 |
| codex t3 | django__django-11283 | False | 44.3 | 0 | 240529 | 0 | 0 |
| codex t3 | django__django-11179 | False | 43.4 | 0 | 196970 | 0 | 0 |

See docs/OFFICIAL.md for protocol, probe results and analysis.

## Official pass-rate uncertainty (95% Wilson intervals)

- autobuild: 58/176 = 33% (95% CI 26%–40%) [3 setup infra-fail(s) included in the denominator; never graded] [repeat-trial consistency, mixed trials/instance: all-pass 11/32, any-pass 19/32]
- codex: 58/175 = 33% (95% CI 27%–40%) [3 setup infra-fail(s) included in the denominator; never graded] [repeat-trial consistency, mixed trials/instance: all-pass 7/32, any-pass 28/32]
- Trial-1 records only (model temperature 0.2), deduplicated by (agent, instance) with last record winning (1 superseded duplicate(s) excluded from rates). Repeat trials (t2+) are listed in the table; see OFFICIAL.md variance notes.
