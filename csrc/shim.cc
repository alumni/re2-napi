#include "./shim.h"

#include <cstdint>
#include <string>
#include <vector>

#include <re2/re2.h>
#include <re2/set.h>

struct ReSet {
    re2::RE2::Set set;
};

static re2::RE2::Options to_options(const ReOptions &from)
{
    re2::RE2::Options options;
    options.set_case_sensitive(from.case_sensitive);
    options.set_one_line(from.one_line);
    options.set_dot_nl(from.dot_nl);
    options.set_log_errors(false); // inappropriate when embedding
    if (from.max_mem)
    {
        options.set_max_mem(from.max_mem);
    }
    return options;
}

static re2::RE2::Anchor to_anchor(int anchor)
{
    return anchor == 2 ? re2::RE2::ANCHOR_BOTH : anchor == 1 ? re2::RE2::ANCHOR_START : re2::RE2::UNANCHORED;
}

re2::RE2 *re_new(const char *pattern, size_t size, const ReOptions *options) noexcept
{
    return new re2::RE2(absl::string_view(pattern, size), to_options(*options));
}

void re_delete(re2::RE2 *re) noexcept
{
    delete re;
}

bool re_ok(const re2::RE2 *re) noexcept
{
    return re->ok();
}

ReBytes re_error(const re2::RE2 *re) noexcept
{
    return {re->error().data(), re->error().size()};
}

ReBytes re_pattern(const re2::RE2 *re) noexcept
{
    return {re->pattern().data(), re->pattern().size()};
}

int re_group_count(const re2::RE2 *re) noexcept
{
    return re->NumberOfCapturingGroups();
}

int re_program_size(const re2::RE2 *re) noexcept
{
    return re->ProgramSize();
}

void re_group_names(const re2::RE2 *re, ReNameVisitor visit, void *context) noexcept
{
    for (const auto &group : re->CapturingGroupNames())
    {
        visit(context, group.second.data(), group.second.size(), group.first);
    }
}

bool re_match(const re2::RE2 *re, const char *text, size_t size, size_t start, int anchor, ReSpan *spans, size_t count) noexcept
{
    if (count <= 1)
    {
        // the common case: no need to prepare space for groups
        absl::string_view match;
        if (!re->Match(absl::string_view(text, size), start, size, to_anchor(anchor), count ? &match : nullptr, static_cast<int>(count)))
        {
            return false;
        }
        if (count)
        {
            spans->start = match.data() - text;
            spans->end = spans->start + match.size();
        }
        return true;
    }

    constexpr size_t kInline = 16;
    absl::string_view few[kInline];
    std::vector<absl::string_view> many;
    absl::string_view *groups = few;
    if (count > kInline)
    {
        many.resize(count);
        groups = many.data();
    }

    if (!re->Match(absl::string_view(text, size), start, size, to_anchor(anchor), groups, static_cast<int>(count)))
    {
        return false;
    }

    for (size_t i = 0; i < count; ++i)
    {
        const auto &group = groups[i];
        if (group.data())
        {
            spans[i].start = group.data() - text;
            spans[i].end = spans[i].start + group.size();
        }
        else
        {
            spans[i].start = spans[i].end = SIZE_MAX;
        }
    }
    return true;
}

ReSet *re_set_new(const ReOptions *options, int anchor) noexcept
{
    return new ReSet{re2::RE2::Set(to_options(*options), to_anchor(anchor))};
}

void re_set_delete(ReSet *set) noexcept
{
    delete set;
}

bool re_set_add(ReSet *set, const char *pattern, size_t size, ReErrorVisitor on_error, void *context) noexcept
{
    std::string error;
    if (set->set.Add(absl::string_view(pattern, size), &error) >= 0)
    {
        return true;
    }
    on_error(context, error.data(), error.size());
    return false;
}

bool re_set_compile(ReSet *set) noexcept
{
    return set->set.Compile();
}

bool re_set_match(const ReSet *set, const char *text, size_t size, ReMatchVisitor visit, void *context, int *error) noexcept
{
    std::vector<int> indices;
    re2::RE2::Set::ErrorInfo info{re2::RE2::Set::kNoError};
    const bool matched = set->set.Match(absl::string_view(text, size), visit ? &indices : nullptr, &info);
    *error = static_cast<int>(info.kind);
    if (matched && visit)
    {
        visit(context, indices.data(), indices.size());
    }
    return matched;
}

int64_t re_default_max_mem() noexcept
{
    return re2::RE2::Options().max_mem();
}
