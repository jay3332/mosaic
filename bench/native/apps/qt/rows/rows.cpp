#include "rows.h"

#include <array>

namespace {

constexpr std::array adjectives = {"pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint", "clean", "elegant", "easy", "angry", "crazy", "helpful", "mushy", "odd", "unsightly", "adorable", "important", "inexpensive", "cheap", "expensive", "fancy"};
constexpr std::array colours = {"red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"};
constexpr std::array nouns = {"table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger", "pizza", "mouse", "keyboard"};

} // namespace

AllRows::AllRows(int count, QObject *parent)
    : QAbstractListModel(parent)
{
    quint32 seed = 1;
    const auto pick = [&seed](const auto &words) {
        seed = seed * 2141 % 1000003;
        return QLatin1StringView(words[seed % words.size()]);
    };
    m_labels.reserve(count);
    for (int i = 0; i < count; i++) {
        const auto adjective = pick(adjectives), colour = pick(colours), noun = pick(nouns);
        m_labels.append(adjective + QLatin1Char(' ') + colour + QLatin1Char(' ') + noun);
    }
}

int AllRows::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_labels.size();
}

QVariant AllRows::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    switch (role) {
    case IdRole: return index.row() + 1;
    case LabelRole: return m_labels[index.row()];
    }
    return {};
}

QHash<int, QByteArray> AllRows::roleNames() const
{
    return {{IdRole, "number"}, {LabelRole, "label"}};
}

Rows::Rows(QObject *parent)
    : QSortFilterProxyModel(parent)
{
    setFilterRole(AllRows::LabelRole);
    setFilterCaseSensitivity(Qt::CaseInsensitive);
    setSourceModel(new AllRows(10000, this));
}
