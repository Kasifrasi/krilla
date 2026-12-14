"""Check the known Krilla fixtures independently of Acrobat and veraPDF."""
from pathlib import Path
import sys
from pypdf import PdfReader

root = Path(sys.argv[1])
if not __debug__:
    raise RuntimeError("Run without -O")


def load(name):
    return PdfReader(root / (name + ".pdf"), strict=True)


def first_field(doc):
    return doc.trailer["/Root"]["/AcroForm"]["/Fields"][0].get_object()


def effective(field, key):
    while key not in field:
        field = field["/Parent"]
    return field[key]


def check_structure(name, count, label_key=None, labels=()):
    doc = load(name)
    catalog = doc.trailer["/Root"]
    assert catalog["/MarkInfo"]["/Marked"].value
    nums = catalog["/StructTreeRoot"]["/ParentTree"]["/Nums"]
    tree = dict(zip(nums[::2], nums[1::2], strict=True))
    ids = set()
    for page in doc.pages:
        assert page["/Tabs"] == "/S"
        for ref in page["/Annots"]:
            widget = ref.get_object()
            assert widget["/Subtype"] == "/Widget"
            key = widget["/StructParent"]
            assert key not in ids
            owner = tree[key].get_object()
            assert owner["/S"] == "/Form"
            if label_key:
                value = owner["/Alt"] if label_key == "/Alt" else effective(widget, label_key)
                assert value == labels[len(ids)], (name, value)
            ids.add(key)
    assert len(ids) == count
    print(name, count, "unique Form associations verified")


check_structure("automatic_UA1", 1, "/TU", ["Amount"])
check_structure("repeated_UA1", 2, "/TU", ["Currency"] * 2)
check_structure("alt_widgets_UA1", 2, "/Alt", ["I agree"] * 2)
check_structure("contents_UA2", 1, "/Contents", ["Amount"])
check_structure("label_UA2", 1)
check_structure("repeated_UA2", 2, "/Contents", ["Payment confirmed, page 1", "Payment confirmed, page 2"])
check_structure("combined_A4_UA2", 1, "/Contents", ["Amount"])

sig = first_field(load("seed_A4"))
assert sig["/FT"] == "/Sig" and sig["/Lock"]["/Action"] == "/All"
assert sig["/SV"]["/DigestMethod"] == ["/SHA256"]
assert sig["/SV"]["/Reasons"] == ["Approved", "Reviewed"]
assert sig["/SV"]["/SubFilter"] == ["/ETSI.CAdES.detached"]
assert sig["/SV"]["/Ff"] == 66
print("SIG-02 verified seed and lock without signing")

parent = first_field(load("inheritance_A4"))
section = parent["/Kids"][0].get_object()
first, second = [kid.get_object() for kid in section["/Kids"][:2]]
for node in (section, first, second):
    assert any(kid == node.indirect_reference for kid in node["/Parent"]["/Kids"])
for prop, wanted in {"/V":"shared", "/DV":"child", "/Ff":3, "/MaxLen":6,
                     "/FT":"/Tx", "/Q":1, "/DA":"/ff0 11 Tf"}.items():
    assert prop not in first
    assert effective(first, prop) == wanted, prop
assert second["/V"] == "local" and second["/Ff"] == 2 and second["/MaxLen"] == 5
print("INHERIT-01 parent chains and effective attributes verified")
