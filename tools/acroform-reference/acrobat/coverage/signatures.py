"""Unsigned, inert two-page fixtures. No private keys, signed bytes or network actions.
The Acrobat document context permits reading but not authoring lock/seed preferences.
"""
from base64 import b64decode
from cryptography import x509
from cryptography.exceptions import InvalidSignature
from hashlib import sha256
from pypdf.generic import (
    ArrayObject, BooleanObject, ByteStringObject, DecodedStreamObject,
    DictionaryObject, IndirectObject, NameObject, NumberObject, TextStringObject,
)


# Static public X.509v3 controls. Generated once with disposable RSA keys
# (never stored), SHA-256, no enrollment addresses or revocation endpoints.
# No trust assignment or interaction with any local certificate store.
POLICY_OID = "1.3.6.1.4.1.32473.1.1"
TEST_ISSUER = b64decode(
    "MIIDcjCCAlqgAwIBAgIBZTANBgkqhkiG9w0BAQsFADA8MR8wHQYDVQQKDBZLcmlsbGEgb2ZmbGluZSBmaXh0dXJl"
    "MRkwFwYDVQQDDBBTeW50aGV0aWMgaXNzdWVyMB4XDTI1MDEwMTAwMDAwMFoXDTM1MDEwMTAwMDAwMFowPDEfMB0G"
    "A1UECgwWS3JpbGxhIG9mZmxpbmUgZml4dHVyZTEZMBcGA1UEAwwQU3ludGhldGljIGlzc3VlcjCCASIwDQYJKoZI"
    "hvcNAQEBBQADggEPADCCAQoCggEBAORBRHlAM1ZlcZ1dvVT8W9AtOaYGDz1Lhs59h0+tr+FljAVhPf6S7vIayxKm"
    "lSzEQvuBtZ8fJaSOs8tmEHaTUkI/GDhV9jIMk35lqa9jnMbnD2I28mnCTxYCugvN0h4nLp4MHXGOei+RMsVS6YSv"
    "BGNDMLIxVKlhUKBsfwhvX06rlkmhB0hrTdW4s900IF3gFr7NZwXou1B7zG282uJmEt3PpIQDFyjXMhjH7U6GhQAG"
    "6hbsEOsY13kqUsMh6zC+whNMjQB8XIf52o+UI4Y3in0fdRHFHRGxTi4tZef5OFF7TH/uSQqsFRmbEhsn4xQpR6To"
    "pxJHHF3SyEXdcths3QsCAwEAAaN/MH0wEgYDVR0TAQH/BAgwBgEB/wIBADAOBgNVHQ8BAf8EBAMCAQYwHQYDVR0O"
    "BBYEFPdO8CjdjuomcF4zNu4gAi764EbBMB8GA1UdIwQYMBaAFPdO8CjdjuomcF4zNu4gAi764EbBMBcGA1UdIAQQ"
    "MA4wDAYKKwYBBAGB/VkBATANBgkqhkiG9w0BAQsFAAOCAQEAJYGkst9mAC3RuGuVto/F2o+yxIvprGV4YH9Yoy3h"
    "FZMpjpbg8J5rQcf2Gcq7+A/G4ErTKyIdRskGqKE8XWcuzKowgTUBbcX2YbrRJ6TeiTotWT4aRnM46qwKNKRM+089"
    "IIaz4wpSac/mtwAQnQT5jI2rLrZBCTeflJI+pn+gCn8T+ZDzYmwXNscpRjBPlwt/DhQs61cLRoV9zQ01pU59psu1"
    "wmRpNqkZd7X9+85LyLVUjfo7xForOJbyCZzS+EUZArlLCD4nzzqIYImePrO8OmTVCQr2oJwlVjux2z4CYS2hOkbA"
    "WhMjp7gRddOyJNDYiARvAHaQsRq2sJHVj+HTdw=="
)
TEST_SUBJECT = b64decode(
    "MIIDbTCCAlWgAwIBAgIBZjANBgkqhkiG9w0BAQsFADA8MR8wHQYDVQQKDBZLcmlsbGEgb2ZmbGluZSBmaXh0dXJl"
    "MRkwFwYDVQQDDBBTeW50aGV0aWMgaXNzdWVyMB4XDTI1MDEwMTAwMDAwMFoXDTM1MDEwMTAwMDAwMFowPTEfMB0G"
    "A1UECgwWS3JpbGxhIG9mZmxpbmUgZml4dHVyZTEaMBgGA1UEAwwRU3ludGhldGljIHN1YmplY3QwggEiMA0GCSqG"
    "SIb3DQEBAQUAA4IBDwAwggEKAoIBAQC2Ww9K69dI18JFZ3YU5oAWmFBLNk1lyDhrNTBLlXwlOhnqZ+Nr/A6u33nj"
    "wIPR28AUtXH+tWXghIPdnWDKFaFeSZs/sPJzsA7azkOMlmxnkywR7VfDFfdXhp+zs6Y6TqtYcuJJ0j28jrfP4Fj3"
    "AAzDly1Hb7rPqocWuhmfs+Zf1zqcMpwM1772LXgXPA6kFVJrWsPAIoylm24lKDqrxSyvSpC2A8eVSv/YtF7k+9Yz"
    "VdbUXoMbgRtFn/jX1WsOFSpM/8p23QEDQNqF0SFS0QbYkiWFadynsat0rB8Ev0/J8G9xBnujaw+iV/BYk2nVLkwU"
    "28zYdeZhPvFku2adIDXrAgMBAAGjeTB3MAwGA1UdEwEB/wQCMAAwDgYDVR0PAQH/BAQDAgeAMB0GA1UdDgQWBBQQ"
    "VkhG33zDU817culdMT5JgVNq2zAfBgNVHSMEGDAWgBT3TvAo3Y7qJnBeMzbuIAIu+uBGwTAXBgNVHSAEEDAOMAwG"
    "CisGAQQBgf1ZAQEwDQYJKoZIhvcNAQELBQADggEBAJpow/0X/Y3TRZC1laz4MfNPgy8IhVn8ADJOpM3vf4PQpVdX"
    "omrRuoZXD+pIJ9ZI39OsMZQYopuokVWiDDDKnSbPdq1A0RCv2ChMg5+SKfauTbLEJVLrNSG3soHpK6LmP3JhjD+S"
    "V3Lvg4tuDXk5LDNqferXdxcVkrdH0+jsZnvPv9GnPv6cQPuow/X6sLUA+aPqAweM+LydMyPESxcVQLVNMb7UAolR"
    "xk0R1SObnEocNoBU3jHZD1ew1J12pt3hyHjlLmNpld1j+He5He/AwLTc6DFi8UA4O4QtQPdrfSMunqMOojndibEY"
    "tWt/ZwqTeC6XJb5Sb6Wq3Iftho6nCZ4="
)


def name(s):
    return NameObject("/" + s)


def pdf(value):
    if isinstance(value, (NameObject, ByteStringObject, IndirectObject, DictionaryObject)):
        return value
    if isinstance(value, str):
        return TextStringObject(value)
    if isinstance(value, bool):
        return BooleanObject(value)
    if isinstance(value, int):
        return NumberObject(value)
    if isinstance(value, list):
        return ArrayObject([pdf(v) for v in value])
    if isinstance(value, dict):
        return DictionaryObject({name(k): pdf(v) for k, v in value.items()})
    raise TypeError(type(value))


def prepare(writer, edition):
    modern = edition == "2.0"
    fields = ArrayObject()
    writer.root_object[name("AcroForm")] = writer._add_object(pdf(dict(Fields=[], SigFlags=1)))
    writer.root_object["/AcroForm"][name("Fields")] = fields
    page = writer.pages[0]
    page[name("Annots")] = ArrayObject()
    drawing = DecodedStreamObject()
    drawing.set_data(b"q 0.8 g 0 0 120 18 re f Q\n")
    drawing.update(pdf(dict(Type=name("XObject"), Subtype=name("Form"),
                            BBox=[0, 0, 120, 18], Resources={})))
    stream = writer._add_object(drawing)

    def add(key, seed=None, lock=None, flags=4, zero=False, split=False, target=False):
        top = 750 - 23 * len(fields)
        rect = [0, 0, 0, 0] if zero else [30, top - 18, 150, top]
        widget = dict(Type=name("Annot"), Subtype=name("Widget"), F=flags,
                      Rect=rect, P=page.indirect_reference, AP=dict(N=stream))
        field = dict(T=key, FT=name("Btn" if target else "Sig"))
        if target:
            field["Ff"] = 65536
        if seed:
            field["SV"] = writer._add_object(pdf(dict(Type=name("SV"), **seed)))
        if lock:
            field["Lock"] = writer._add_object(pdf(dict(Type=name("SigFieldLock"), **lock)))
        if split:
            parent = writer._add_object(pdf(field))
            child = writer._add_object(pdf(dict(Parent=parent, **widget)))
            parent.get_object()[name("Kids")] = ArrayObject([child])
            fields.append(parent)
            page["/Annots"].append(child)
        else:
            obj = writer._add_object(pdf(dict(**field, **widget)))
            fields.append(obj)
            page["/Annots"].append(obj)

    add("TargetA", target=True)
    add("TargetB", target=True)
    add("Split", split=True)
    add("Zero", zero=True)
    add("Concealed", flags=2)
    add("Paper", flags=36)
    for n, action in enumerate(("All", "Include", "Exclude"), 1):
        lock = dict(Action=name(action))
        if n > 1:
            lock["Fields"] = ["TargetA", "TargetB"] if n == 2 else ["TargetB"]
        if modern:
            lock["P"] = n
        add("Lock" + action, lock=lock)
    add("PlainLock", lock=dict(Action=name("All")))
    add("Required", dict(Ff=127, Filter=name("Adobe.PPKLite"),
                         SubFilter=[name("adbe.pkcs7.detached")],
                         DigestMethod=[name("SHA256"), name("SHA384")],
                         Reasons=["Reviewed", "Approved"], LegalAttestation=["Witness"],
                         AddRevInfo=True, MDP=dict(P=2),
                         TimeStamp=dict(URL="https://example.invalid/tsa", Ff=1)))
    add("Preference", dict(Reasons=["Read"], Filter=name("Adobe.PPKLite")))
    add("Suppress", dict(Ff=8, Reasons=["."]))
    add("NoReasons", dict(Ff=8))
    add("Approval", dict(MDP=dict(P=0)))
    add("Certification", dict(MDP=dict(P=1)))
    add("Comments", dict(MDP=dict(P=3)))
    add("Stamp", dict(TimeStamp=dict(URL="https://example.invalid/optional", Ff=0)))
    add("Format", dict(Ff=2, SubFilter=[name("adbe.pkcs7.detached"),
                                        name("ETSI.CAdES.detached" if modern else "adbe.pkcs7.sha1")],
                       DigestMethod=[name("SHA256" if modern else "SHA1")]))
    add("LevelOne", dict(V=1))
    add("LevelTwo", dict(V=2))
    add("Version", dict(V=3 if modern else 2, Ff=4))
    for state in ("true", "false", "auto"):
        seed = dict(Reasons=["Read"])
        if modern:
            seed.update(LockDocument=name(state), Ff=0 if state == "auto" else 128)
        add("Document" + state, seed)
    add("Artwork", dict(Ff=256, AppearanceFilter="Initials") if modern else dict(Reasons=["Read"]))
    add("Certificate", dict(Cert=dict(Type=name("SVCert"), Ff=40,
                                      SubjectDN=[dict(CN="Review", O="Fixture")],
                                      KeyUsage=["10XXXXXXX", "01XXXXXXX"],
                                      URL="https://example.invalid/enroll", URLType=name("Browser"))))
    add("PublicDER", dict(Cert=dict(Type=name("SVCert"), Ff=7,
                                    Subject=[ByteStringObject(TEST_SUBJECT)],
                                    Issuer=[ByteStringObject(TEST_ISSUER)],
                                    OID=[ByteStringObject(POLICY_OID.encode("ascii"))])))
    add("PrivateSV", dict(Reasons=["Control"], XXKA_Handler=dict(Mode=name("First")),
                          XXKB_Handler=dict(Mode=name("Second"))))
    for key in ("Policy", "Wildcard", "Omitted"):
        cert = dict(Type=name("SVCert"))
        if modern:
            cert["SignaturePolicyOID"] = "1.2.3.4"
            if key == "Policy":
                cert.update(SignaturePolicyHashAlgorithm=name("SHA256"),
                            SignaturePolicyHashValue=ByteStringObject(sha256(b"policy").digest()),
                            SignaturePolicyCommitmentType=["1.2.3.5", "1.2.3.6"])
            if key == "Wildcard":
                cert["SignaturePolicyCommitmentType"] = [""]
        add(key, dict(Cert=cert))

def verify(reader, edition, check):
    """Distinguish preserved input from the new signature created by JavaScript."""
    modern = edition == "2.0"
    objects = {f.get_object()["/T"]: f.get_object() for f in reader.root_object["/AcroForm"]["/Fields"]}
    live = objects["LiveSig"]
    check("sig-live-type", live["/FT"], "/Sig")
    check("sig-live-empty", "/V" in live, False)
    widgets = [live] if live.get("/Subtype") == "/Widget" else [k.get_object() for k in live["/Kids"]]
    check("sig-live-count", len(widgets), 1)
    check("sig-live-position", list(widgets[0]["/Rect"]), [30, 672, 150, 690])
    check("sig-live-page", sum(k.get_object() is widgets[0] for k in reader.pages[1]["/Annots"]), 1)
    split = objects["Split"]
    widget = split["/Kids"][0].get_object()
    check("sig-child", widget["/Parent"] is split and widget["/Subtype"] == "/Widget", True)
    check("sig-appearance", widget["/AP"]["/N"].get_data().strip(), b"q 0.8 g 0 0 120 18 re f Q")
    check("sig-zero-rect", list(objects["Zero"]["/Rect"]), [0, 0, 0, 0])
    check("sig-flags", [objects[s]["/F"] for s in ("Concealed", "Paper")], [2, 36])
    locked = [objects["Lock" + action] for action in ("All", "Include", "Exclude")]
    check("sig-lock-indirect", all(isinstance(f.raw_get("/Lock"), IndirectObject) for f in locked), True)
    locks = [f["/Lock"] for f in locked]
    check("sig-lock-type", [f.get("/Type") for f in locks], ["/SigFieldLock"] * 3)
    check("sig-lock-action", [f["/Action"] for f in locks], ["/All", "/Include", "/Exclude"])
    check("sig-lock-fields", [list(f.get("/Fields", [])) for f in locks],
          [[], ["TargetA", "TargetB"], ["TargetB"]])
    check("sig-lock-permissions", [f.get("/P") for f in locks], [1, 2, 3] if modern else [None] * 3)
    check("sig-lock-omit", "/P" in objects["PlainLock"]["/Lock"], False)
    check("sig-seed-indirect", isinstance(objects["Required"].raw_get("/SV"), IndirectObject), True)
    sv = objects["Required"]["/SV"]
    check("sig-seed-type", sv["/Type"], "/SV")
    check("sig-attestation", list(sv["/LegalAttestation"]), ["Witness"])
    check("sig-timestamp", [sv["/TimeStamp"]["/URL"], sv["/TimeStamp"]["/Ff"],
                            objects["Stamp"]["/SV"]["/TimeStamp"]["/Ff"]],
          ["https://example.invalid/tsa", 1, 0])
    check("sig-revocation", bool(sv["/AddRevInfo"].value), True)
    check("sig-parser-mask", objects["Version"]["/SV"]["/Ff"], 4)
    check("sig-parser", [objects[k]["/SV"]["/V"] for k in ("LevelOne", "LevelTwo", "Version")],
          [1, 2, 3 if modern else 2])
    check("sig-parser-integer", isinstance(objects["Version"]["/SV"]["/V"], NumberObject), True)
    check("sig-absent-reasons", "/Reasons" in objects["NoReasons"]["/SV"], False)
    check("sig-mdp", [objects[k]["/SV"]["/MDP"]["/P"] for k in
                      ("Approval", "Certification", "Required", "Comments")], [0, 1, 2, 3])
    check("sig-advisory-absence", [k for k in ("/MDP", "/Ff", "/DigestMethod", "/AddRevInfo")
                                   if k in objects["Preference"]["/SV"]], [])
    check("sig-lock-names", [objects["Document" + s]["/SV"].get("/LockDocument")
                             for s in ("true", "false", "auto")],
          ["/true", "/false", "/auto"] if modern else [None] * 3)
    cert = objects["Certificate"]["/SV"]["/Cert"]
    check("sig-cert-type", cert["/Type"], "/SVCert")
    check("sig-dn", dict(cert["/SubjectDN"][0]), {"/CN": "Review", "/O": "Fixture"})
    check("sig-key-usage", list(cert["/KeyUsage"]), ["10XXXXXXX", "01XXXXXXX"])
    check("sig-browser", cert["/URLType"], "/Browser")
    policy, wildcard, omitted = (objects[k]["/SV"]["/Cert"] for k in ("Policy", "Wildcard", "Omitted"))
    check("sig-policy-oid", policy.get("/SignaturePolicyOID"), "1.2.3.4" if modern else None)
    check("sig-policy-independent", any(k in policy for k in ("/OID", "/Issuer", "/Ff")), False)
    digest = policy.get("/SignaturePolicyHashValue")
    check("sig-policy-digest", digest.original_bytes.hex() if digest else None,
          sha256(b"policy").hexdigest() if modern else None)
    check("sig-policy-name", policy.get("/SignaturePolicyHashAlgorithm"), "/SHA256" if modern else None)
    key = "/SignaturePolicyCommitmentType"
    check("sig-commitments", list(policy.get(key, [])), ["1.2.3.5", "1.2.3.6"] if modern else [])
    check("sig-any-commitment", list(wildcard.get(key, [])), [""] if modern else [])
    check("sig-no-commitment", key in omitted or "/SignaturePolicyHashValue" in omitted, False)

    private = objects["PrivateSV"]["/SV"]
    check("sig-private", [private.get(k, {}).get("/Mode") for k in ("/XXKA_Handler", "/XXKB_Handler")],
          ["/First", "/Second"])
    public = objects["PublicDER"]["/SV"]["/Cert"]
    check("sig-public-mask", public["/Ff"], 7)
    for key, expected in (("Subject", TEST_SUBJECT), ("Issuer", TEST_ISSUER)):
        check("sig-der-" + key.lower(), [sha256(v.original_bytes).hexdigest() for v in public["/" + key]],
              [sha256(expected).hexdigest()])
    check("sig-oid", [s.original_bytes for s in public["/OID"]], [POLICY_OID.encode("ascii")])
    leaf, issuer = [x509.load_der_x509_certificate(public[k][0].original_bytes)
                    for k in ("/Subject", "/Issuer")]
    check("sig-x509-version", [obj.version.name for obj in (leaf, issuer)], ["v3", "v3"])
    check("sig-x509-dn", [leaf.subject.rfc4514_string(), leaf.issuer.rfc4514_string()],
          ["CN=Synthetic subject,O=Krilla offline fixture", "CN=Synthetic issuer,O=Krilla offline fixture"])
    check("sig-x509-usage", [(u.digital_signature, u.key_cert_sign) for u in
          (cert.extensions.get_extension_for_class(x509.KeyUsage).value for cert in (leaf, issuer))],
          [(True, False), (False, True)])
    policies = leaf.extensions.get_extension_for_class(x509.CertificatePolicies).value
    check("sig-x509-policy", [v.policy_identifier.dotted_string for v in policies], [POLICY_OID])
    for key, obj in (("direct", leaf), ("self", issuer)):
        try:
            obj.verify_directly_issued_by(issuer)
            result = True
        except (ValueError, TypeError, InvalidSignature):
            result = False
        check("sig-x509-" + key, result, True)
