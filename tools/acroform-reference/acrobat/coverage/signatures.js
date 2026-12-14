// Unsigned synthetic fields supplied by signatures.py. No credential lookup,
// signature validation, network request or change to Acrobat security settings.
// Reference: Adobe Acrobat JavaScript API, Field.signatureGetSeedValue and getLock.
function signatures(doc, check, edition) {
    var modern = edition === "2.0";
    function seed(field) { return doc.getField(field).signatureGetSeedValue(); }
    // Do not turn viewer limitations into passing assertions. Keep each API
    // failure local and compare the preserved PDF tokens independently.
    function observe(key, read, expected) {
        var actual;
        try { actual = read(); } catch (e) { actual = String(e); }
        check(key, actual, expected);
    }
    attempt("creation", function () {
        var f = doc.addField("LiveSig", "signature", 1, [30, 690, 150, 672]);
        check("sig-type", f.type, "signature");
        check("sig-page", f.page, 1);
        check("sig-bounds", f.rect.join(","), "30,690,150,672");
        check("sig-empty", f.value, "");
    });
    attempt("placements", function () {
        check("sig-split", doc.getField("Split").type, "signature");
        var rect = doc.getField("Zero").rect;
        check("sig-zero", [rect[2]-rect[0], rect[1]-rect[3]].join(","), "0,0");
        check("sig-hidden", doc.getField("Concealed").display, display.hidden);
        check("sig-noview", doc.getField("Paper").display, display.noView);
    });
    attempt("locks", function () {
        var a = doc.getField("LockAll").getLock();
        var i = doc.getField("LockInclude").getLock();
        var e = doc.getField("LockExclude").getLock();
        check("sig-all", a.action, "All");
        check("sig-include", i.action, "Include");
        check("sig-exclude", e.action, "Exclude");
        check("sig-include-names", i.fields.join(","), "TargetA,TargetB");
        check("sig-exclude-names", e.fields.join(","), "TargetB");
        check("sig-target", doc.getField(i.fields[0]).name, "TargetA");
    });
    attempt("required", function () {
        var s = seed("Required");
        check("sig-mask", s.flags, 127);
        check("sig-handler", s.filter, "Adobe.PPKLite");
        check("sig-digests", s.digestMethod.sort().join(","), "SHA256,SHA384");
        check("sig-reasons", s.reasons.join(","), "Reviewed,Approved");
        observe("sig-attest", function () { return s.legalAttestations || s.legalAttestation; }, "Witness");
        observe("sig-revoke", function () { return s.shouldAddRevInfo; }, true);
        observe("sig-stamp-url", function () { return s.timeStampspec.url; }, "https://example.invalid/tsa");
        observe("sig-stamp-flag", function () { return s.timeStampspec.flags; }, 1);
        observe("sig-stamp-optional", function () { return seed("Stamp").timeStampspec.flags; }, 0);
    });
    attempt("levels", function () {
        observe("sig-level-one", function () { return seed("LevelOne").version; }, 1);
    });
    attempt("level-two", function () {
        observe("sig-level-two", function () { return seed("LevelTwo").version; }, 2);
    });
    attempt("level-current", function () {
        observe("sig-level-current", function () { return seed("Version").version; }, modern ? 3 : 2);
        observe("sig-level-mask", function () { return seed("Version").flags; }, 4);
    });
    attempt("preferences", function () {
        check("sig-default-mask", Number(seed("Preference").flags || 0), 0);
        check("sig-advisory-reason", seed("Preference").reasons[0], "Read");
        check("sig-period", seed("Suppress").reasons.join(","), ".");
        check("sig-period-mask", seed("Suppress").flags, 8);
        check("sig-absent-mask", seed("NoReasons").flags, 8);
    });
    attempt("formats", function () {
        var s = seed("Format");
        check("sig-order", s.subFilter.join(","), "adbe.pkcs7.detached," +
              (modern ? "ETSI.CAdES.detached" : "adbe.pkcs7.sha1"));
        check("sig-format-mask", s.flags, 2);
        check("sig-digest", s.digestMethod[0], modern ? "SHA256" : "SHA1");
    });
    attempt("mdp", function () {
        check("sig-mdp-one", seed("Certification").mdp, "allowNone");
        check("sig-mdp-two", seed("Required").mdp, "default");
        check("sig-mdp-three", seed("Comments").mdp, "defaultAndComments");
    });
    attempt("certificate", function () {
        var c = seed("Certificate").certspec;
        check("sig-cert-mask", c.flags, 40);
        check("sig-cert-url", c.url, "https://example.invalid/enroll");
        check("sig-cert-usage", c.keyUsage.length, 2);
        check("sig-cert-dn", c.subjectDN.length, 1);
    });
    attempt("public-der", function () {
        observe("sig-public-mask", function () { return seed("PublicDER").certspec.flags; }, 7);
        observe("sig-public-subject", function () {
            return seed("PublicDER").certspec.subject[0].subjectCN;
        }, "Synthetic subject");
        observe("sig-public-issuer", function () {
            return seed("PublicDER").certspec.issuer[0].subjectCN;
        }, "Synthetic issuer");
        observe("sig-public-oid", function () {
            return seed("PublicDER").certspec.oid.join(",");
        }, "1.3.6.1.4.1.32473.1.1");
        observe("sig-private-neighbor", function () {
            return seed("PrivateSV").reasons[0];
        }, "Control");
    });
    attempt("extensions", function () {
        var f = seed("Artwork");
        check("sig-art-mask", Number(f.flags || 0), modern ? 256 : 0);
        check("sig-art-name", String(f.appearanceFilter || ""), modern ? "Initials" : "");
        var t = seed("Documenttrue"), n = seed("Documentfalse");
        check("sig-doc-mask", Number(t.flags || 0), modern ? 128 : 0);
        check("sig-doc-yes", String(t.lockDocument || "auto"), modern ? "true" : "auto");
        check("sig-doc-no", String(n.lockDocument || "auto"), modern ? "false" : "auto");
        check("sig-doc-auto", String(seed("Documentauto").lockDocument || "auto"), "auto");
    });
}
